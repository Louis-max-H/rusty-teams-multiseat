//! Starts the parts of one signed-in account: its cache, its browser and backend, and its state.
use std::path::{Path, PathBuf};
use std::sync::Arc;

use app_base::accounts::{Account, Accounts};
use app_base::orgs::{ORGS_FILE, Orgs};
use gpui_kit::*;
use store::Store;
use tokio::sync::mpsc;

use crate::app_state::{AppState, Mode};
use crate::backend::BackendEvent;

pub struct AccountRuntime {
    pub account: Account,
    pub store: Arc<Store>,
    pub orgs: Orgs,
    pub orgs_path: Option<PathBuf>,
    pub receiver: Option<mpsc::UnboundedReceiver<BackendEvent>>,
}

/// The two demo accounts: the main demo company and a small second tenant.
pub fn demo_accounts() -> (Accounts, Vec<AccountRuntime>) {
    let mut accounts = Accounts::default();
    let mut second = accounts.add();
    second.id = crate::demo_second_account::ACCOUNT_ID.to_owned();
    second.name = crate::demo_second_account::USER_NAME.to_owned();
    second.email = crate::demo_second_account::USER_EMAIL.to_owned();
    second.color = Some(crate::demo_second_account::COLOR.to_owned());
    // The first account keeps the scheme's own colour, as after a real first sign-in.
    accounts.list[1] = second.clone();
    let primary_store = Store::open_in_memory().expect("in-memory store");
    crate::demo::seed(&primary_store);
    let second_store = Store::open_in_memory().expect("in-memory store");
    crate::demo_second_account::seed(&second_store);
    let runtimes = vec![
        AccountRuntime {
            account: accounts.list[0].clone(),
            store: Arc::new(primary_store),
            orgs: Orgs::default(),
            orgs_path: None,
            receiver: None,
        },
        AccountRuntime {
            account: second,
            store: Arc::new(second_store),
            orgs: Orgs::default(),
            orgs_path: None,
            receiver: None,
        },
    ];
    (accounts, runtimes)
}

/// An added account's cache and org list: below `accounts/<id>/`, opened like the first account's.
pub fn open_added_account(account: &Account, root: &Path) -> (Arc<Store>, Orgs, PathBuf) {
    let folder = account.data_dir(root);
    let _ = std::fs::create_dir_all(&folder);
    let orgs_path = folder.join(ORGS_FILE);
    let orgs = Orgs::load(&orgs_path);
    let store = crate::open_store(&folder.join(orgs.database_file()));
    (Arc::new(store), orgs, orgs_path)
}

/// Starts an added account's browser and backend. Its sign-in window opens at once when its
/// profile is new.
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub fn start_added_account(
    account: &Account,
    root: &Path,
    ringable: bool,
    activity: tokio::sync::watch::Receiver<bool>,
) -> AccountRuntime {
    let (store, orgs, orgs_path) = open_added_account(account, root);
    let (events, receiver) = mpsc::unbounded_channel();
    let transport = crate::linux_browser::start_account(account, events.clone());
    let mut backend_events = crate::backend::start(
        account.id.clone(),
        store.clone(),
        transport,
        ringable,
        activity,
        orgs.active_guest().map(|org| org.id.clone()),
        None,
    );
    app_base::runtime::handle().spawn(async move {
        while let Some(event) = backend_events.recv().await {
            if events.send(event).is_err() {
                break;
            }
        }
    });
    AccountRuntime {
        account: account.clone(),
        store,
        orgs,
        orgs_path: Some(orgs_path),
        receiver: Some(receiver),
    }
}

/// Creates the account's state and feeds it its backend events.
pub fn spawn_state(
    runtime: AccountRuntime,
    mode: Mode,
    refused_org: Option<String>,
    cx: &mut App,
) -> Entity<AppState> {
    let AccountRuntime {
        account,
        store,
        orgs,
        orgs_path,
        receiver,
    } = runtime;
    let primary = account.is_primary();
    let state = cx.new(|_| {
        let mut state = AppState::new(store, mode);
        state.account_id = account.id.clone();
        state.orgs = orgs;
        state.orgs_path = orgs_path;
        if primary {
            state.refused_org = refused_org;
        }
        state
    });
    let Some(mut receiver) = receiver else {
        return state;
    };
    let receiving = state.clone();
    let account_id = account.id.clone();
    cx.spawn(async move |cx| {
        while let Some(event) = receiver.recv().await {
            let kind = event.kind();
            let started = std::time::Instant::now();
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            if primary {
                crate::linux_browser::note_backend_event(&event);
                if let BackendEvent::GuestOrgRefused(tenant_id) = &event
                    && !receiving.read_with(cx, |state, _| state.call.is_some())
                    && crate::linux_browser::request_guest_sign_in(tenant_id)
                {
                    continue;
                }
            } else {
                crate::linux_browser::note_account_event(&account_id, &event);
            }
            #[cfg(not(any(target_os = "linux", target_os = "macos")))]
            let _ = &account_id;
            receiving.update(cx, |state, cx| state.apply(event, cx));
            app_base::diagnostics::record_if_slow(&kind, started.elapsed());
        }
    })
    .detach();
    state
}
