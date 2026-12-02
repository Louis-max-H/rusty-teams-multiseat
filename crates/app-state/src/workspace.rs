//! Every signed-in account of the window and which one is focused (ADR 0026).
//!
//! Each account has its own [`AppState`] with its own store and backend. The window shows the
//! focused account's state; the chat list also lists the other accounts' chats.
use std::path::PathBuf;

use app_base::accounts::{Account, Accounts, PRIMARY_ID};
use gpui_kit::*;

use crate::app_state::{AppEvent, AppHandle, AppState, Selection};

pub use app_base::accounts::DUPLICATE_ACCOUNT_FLAG;

pub struct AccountEntry {
    pub account: Account,
    pub state: Entity<AppState>,
    _subscription: Subscription,
}

/// Builds the state of an account added while the app runs: its store, browser and backend.
/// Set by the app, which owns those parts.
pub struct AccountStarter(pub std::rc::Rc<dyn Fn(&Account, &mut App) -> Option<Entity<AppState>>>);

impl Global for AccountStarter {}

pub struct Workspace {
    accounts: Accounts,
    path: Option<PathBuf>,
    entries: Vec<AccountEntry>,
    focused: String,
    /// The chat list's account filter: `None` lists every account.
    filter: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceEvent {
    /// Another account's conversations are shown now.
    Focused,
    /// An account was added, renamed or recoloured, or the filter changed.
    Changed,
}

impl EventEmitter<WorkspaceEvent> for Workspace {}

pub struct WorkspaceHandle(pub Entity<Workspace>);

impl Global for WorkspaceHandle {}

impl Workspace {
    /// `path` is `None` in demo, where nothing is saved.
    pub fn new(accounts: Accounts, path: Option<PathBuf>) -> Self {
        let focused = accounts
            .focused
            .clone()
            .unwrap_or_else(|| PRIMARY_ID.to_owned());
        Workspace {
            accounts,
            path,
            entries: Vec::new(),
            focused,
            filter: None,
        }
    }

    pub fn handle(cx: &App) -> Option<Entity<Workspace>> {
        cx.try_global::<WorkspaceHandle>()
            .map(|handle| handle.0.clone())
    }

    /// The cache that holds app-wide settings (language, updates, diagnostics, quit question):
    /// the first account's, whichever account's settings are open.
    pub fn app_store(cx: &App) -> Option<std::sync::Arc<store::Store>> {
        let workspace = Self::handle(cx)?;
        let state = workspace.read(cx).state_of(PRIMARY_ID)?;
        Some(state.read(cx).store.clone())
    }

    /// Whether any account is in a call, e.g. before quitting.
    pub fn any_in_call(cx: &App) -> bool {
        Self::handle(cx).is_some_and(|workspace| {
            workspace
                .read(cx)
                .entries()
                .iter()
                .any(|entry| entry.state.read(cx).in_call())
        })
    }

    pub fn add_entry(&mut self, account: Account, state: Entity<AppState>, cx: &mut Context<Self>) {
        let account_id = account.id.clone();
        let subscription = cx.subscribe(&state, move |this, _, event: &AppEvent, cx| {
            if matches!(
                event,
                AppEvent::Status | AppEvent::Directory | AppEvent::Sidebar
            ) {
                this.learn_identity(&account_id, cx);
                cx.notify();
            }
        });
        self.entries.retain(|entry| entry.account.id != account.id);
        self.entries.push(AccountEntry {
            account,
            state,
            _subscription: subscription,
        });
        if self.state_of(&self.focused).is_none() {
            self.focused = PRIMARY_ID.to_owned();
        }
    }

    pub fn entries(&self) -> &[AccountEntry] {
        &self.entries
    }

    pub fn has_several(&self) -> bool {
        self.entries.len() > 1
    }

    pub fn focused_id(&self) -> &str {
        &self.focused
    }

    pub fn focused_account(&self) -> Option<&Account> {
        self.account(&self.focused)
    }

    pub fn focused_state(&self) -> Option<Entity<AppState>> {
        self.state_of(&self.focused)
    }

    pub fn account(&self, id: &str) -> Option<&Account> {
        self.entries
            .iter()
            .find(|entry| entry.account.id == id)
            .map(|entry| &entry.account)
    }

    pub fn state_of(&self, id: &str) -> Option<Entity<AppState>> {
        self.entries
            .iter()
            .find(|entry| entry.account.id == id)
            .map(|entry| entry.state.clone())
    }

    /// The account a state belongs to.
    pub fn account_of(&self, state: &Entity<AppState>) -> Option<&Account> {
        self.entries
            .iter()
            .find(|entry| entry.state.entity_id() == state.entity_id())
            .map(|entry| &entry.account)
    }

    pub fn filter(&self) -> Option<&str> {
        self.filter.as_deref()
    }

    /// Lists one account only (`Some`), which also shows its conversations, or every account (`None`).
    pub fn set_filter(&mut self, filter: Option<String>, cx: &mut Context<Self>) {
        if let Some(id) = filter.as_deref() {
            if self.account(id).is_none() {
                return;
            }
            self.focus(id, cx);
        }
        if self.filter != filter {
            self.filter = filter;
            cx.emit(WorkspaceEvent::Changed);
            cx.notify();
        }
    }

    /// Shows `id`'s conversations in the window; its theme and settings follow.
    pub fn focus(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.focused == id {
            return;
        }
        let Some(state) = self.state_of(id) else {
            return;
        };
        self.focused = id.to_owned();
        if self.filter.as_deref().is_some_and(|filter| filter != id) {
            self.filter = Some(id.to_owned());
        }
        cx.set_global(AppHandle(state));
        self.accounts.focused = Some(id.to_owned());
        self.save();
        cx.emit(WorkspaceEvent::Focused);
        cx.notify();
    }

    /// Focuses `account_id` and opens `selection` there, e.g. a chat of another account clicked in the list.
    pub fn open_in(&mut self, account_id: &str, selection: Selection, cx: &mut Context<Self>) {
        let Some(state) = self.state_of(account_id) else {
            return;
        };
        self.focus(account_id, cx);
        state.update(cx, |state, cx| state.select(selection, cx));
    }

    /// Adds an account and opens its sign-in window. The new account is focused, so its sign-in
    /// progress shows in the window.
    pub fn add_account(&mut self, cx: &mut Context<Self>) {
        if self.path.is_none() {
            return;
        }
        let account = self.accounts.add();
        self.save();
        // The starter needs `&mut App`, which this entity's update holds: run it after the update.
        let account_for_start = account;
        cx.defer(move |cx| {
            let Some(start) = cx
                .try_global::<AccountStarter>()
                .map(|starter| starter.0.clone())
            else {
                return;
            };
            let Some(state) = start(&account_for_start, cx) else {
                return;
            };
            if let Some(workspace) = Workspace::handle(cx) {
                workspace.update(cx, |workspace, cx| {
                    workspace.add_entry(account_for_start.clone(), state, cx);
                    workspace.focus(&account_for_start.id, cx);
                    cx.emit(WorkspaceEvent::Changed);
                });
            }
        });
    }

    /// Removes an added account. Its browser and backend still run, so the app restarts; the
    /// account's folders and browser profile are deleted before the next start's browsers run.
    pub fn remove_account(&mut self, id: &str, cx: &mut Context<Self>) {
        self.remove_and_restart(id, None, cx);
    }

    fn remove_and_restart(
        &mut self,
        id: &str,
        added: Option<(&str, &str)>,
        cx: &mut Context<Self>,
    ) {
        if self.path.is_none() || !self.accounts.remove(id) {
            return;
        }
        if self.focused == id {
            self.focused = PRIMARY_ID.to_owned();
        }
        self.save();
        match crate::org_actions::relaunch(added) {
            Ok(()) => cx.quit(),
            Err(error) => {
                crate::diagnostics::record(format!(
                    "accounts: restart after removal failed: {error}"
                ));
                if let Some(state) = self.focused_state() {
                    let text = app_base::ui_locale::tr("notice.generic_detail")
                        .replace("%{detail}", &crate::notice::short_error(&error));
                    state.update(cx, |state, cx| state.raise_notice(text, None, cx));
                }
            }
        }
    }

    pub fn set_color(&mut self, id: &str, color: Option<&str>, cx: &mut Context<Self>) {
        let Some(account) = self.accounts.get_mut(id) else {
            return;
        };
        account.color = color.map(str::to_owned);
        let account = account.clone();
        if let Some(entry) = self.entries.iter_mut().find(|entry| entry.account.id == id) {
            entry.account = account;
        }
        self.save();
        cx.emit(WorkspaceEvent::Changed);
        cx.notify();
    }

    /// Takes the name, email and user id an account's state learned after sign-in. The same user
    /// signed in twice keeps the older account and removes the new one.
    fn learn_identity(&mut self, account_id: &str, cx: &mut Context<Self>) {
        let Some(state) = self.state_of(account_id) else {
            return;
        };
        let (user_id, name, email) = {
            let state = state.read(cx);
            let Some(me) = state.directory.me.as_ref() else {
                return;
            };
            (
                me.user_id.clone(),
                me.display_name.clone(),
                state.own_email.clone(),
            )
        };
        if user_id.is_empty() {
            return;
        }
        if account_id != PRIMARY_ID
            && let Some(other) = self.accounts.other_with_user(&user_id, account_id)
        {
            let label = other.label().to_owned();
            self.remove_and_restart(account_id, Some((DUPLICATE_ACCOUNT_FLAG, &label)), cx);
            return;
        }
        let Some(account) = self.accounts.get_mut(account_id) else {
            return;
        };
        let changed = account.user_id.as_deref() != Some(user_id.as_str())
            || (!name.is_empty() && account.name != name)
            || (!email.is_empty() && account.email != email);
        if !changed {
            return;
        }
        account.user_id = Some(user_id);
        if !name.is_empty() {
            account.name = name;
        }
        if !email.is_empty() {
            account.email = email;
        }
        let account = account.clone();
        if let Some(entry) = self
            .entries
            .iter_mut()
            .find(|entry| entry.account.id == account_id)
        {
            entry.account = account;
        }
        self.save();
        cx.emit(WorkspaceEvent::Changed);
    }

    fn save(&self) {
        let Some(path) = &self.path else {
            return;
        };
        if let Err(error) = self.accounts.save(path) {
            crate::diagnostics::record(format!(
                "accounts: {} not saved: {error}",
                app_base::accounts::ACCOUNTS_FILE
            ));
        }
    }
}
