//! The work accounts signed in side by side, each with its own browser profile, cache and colour.
//!
//! The first account keeps the paths it had before several accounts existed (`cache.sqlite3`,
//! `orgs.json`, the default browser profile and port), so nothing moves on disk. Each added
//! account lives under `accounts/<id>/` and gets a browser profile and port of its own.
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const ACCOUNTS_FILE: &str = "accounts.json";
pub const PRIMARY_ID: &str = "primary";
/// Start flag that names an account removed as a duplicate, so the next start can say so.
pub const DUPLICATE_ACCOUNT_FLAG: &str = "--duplicate-account";
const ACCOUNTS_DIR: &str = "accounts";
const ID_PREFIX: &str = "account-";
/// Ports after the first account's debug port; the first account keeps the browser default.
const FIRST_EXTRA_PORT: u16 = 9300;

/// Colours a user can give an account: the list marker and the accent of the window while
/// one of its conversations is open. `None` keeps the colour scheme's own accent.
pub const COLORS: [AccountColor; 6] = [
    AccountColor {
        id: "blue",
        rgb: 0x4a63d8,
    },
    AccountColor {
        id: "green",
        rgb: 0x1f7a45,
    },
    AccountColor {
        id: "purple",
        rgb: 0x7b4bc4,
    },
    AccountColor {
        id: "orange",
        rgb: 0xb8561c,
    },
    AccountColor {
        id: "teal",
        rgb: 0x0b7a86,
    },
    AccountColor {
        id: "pink",
        rgb: 0xc23b7a,
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccountColor {
    pub id: &'static str,
    pub rgb: u32,
}

pub fn color_by_id(id: &str) -> Option<AccountColor> {
    COLORS.into_iter().find(|color| color.id == id)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    /// `primary` for the first account, `account-<n>` for added ones. Never an object id, so a
    /// folder is named before the sign-in tells who the account is.
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub email: String,
    /// Object id of the signed-in user, known after the first sign-in; finds a duplicate.
    #[serde(default)]
    pub user_id: Option<String>,
    #[serde(default)]
    pub color: Option<String>,
    /// Debug port of the account's browser; `None` is the browser default (first account).
    #[serde(default)]
    pub port: Option<u16>,
}

impl Account {
    pub fn primary() -> Account {
        Account {
            id: PRIMARY_ID.to_owned(),
            name: String::new(),
            email: String::new(),
            user_id: None,
            color: None,
            port: None,
        }
    }

    pub fn is_primary(&self) -> bool {
        self.id == PRIMARY_ID
    }

    pub fn color(&self) -> Option<AccountColor> {
        self.color.as_deref().and_then(color_by_id)
    }

    /// The folder that holds this account's cache and org list, below the app's data folder.
    pub fn data_dir(&self, root: &Path) -> PathBuf {
        if self.is_primary() {
            root.to_path_buf()
        } else {
            root.join(ACCOUNTS_DIR).join(&self.id)
        }
    }

    /// The browser profile name for this account, derived from the first account's name.
    pub fn profile_name(&self, primary_profile: &str) -> String {
        if self.is_primary() {
            primary_profile.to_owned()
        } else {
            format!("{primary_profile}-{}", self.id)
        }
    }

    /// A short name for chips: the name, else the email.
    pub fn short_label(&self) -> &str {
        if !self.name.is_empty() {
            &self.name
        } else {
            &self.email
        }
    }

    /// What the account menu and toasts call the account: its email, else its name.
    pub fn label(&self) -> &str {
        if !self.email.is_empty() {
            &self.email
        } else {
            &self.name
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Accounts {
    pub list: Vec<Account>,
    /// Account whose conversations the window showed last.
    #[serde(default)]
    pub focused: Option<String>,
    /// Ids of removed accounts whose folders are deleted on the next start, before any browser runs.
    #[serde(default)]
    pub removed: Vec<String>,
}

impl Default for Accounts {
    fn default() -> Self {
        Accounts {
            list: vec![Account::primary()],
            focused: None,
            removed: Vec::new(),
        }
    }
}

impl Accounts {
    pub fn path() -> Option<PathBuf> {
        crate::support::local_data_dir().map(|root| root.join(ACCOUNTS_FILE))
    }

    /// A missing or unreadable file is the first account alone. The first account is always kept
    /// first, and ids that are not safe as folder names are dropped.
    pub fn load(path: &Path) -> Accounts {
        let loaded: Accounts = std::fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        loaded.normalized()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let bytes = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(path, bytes)
    }

    fn normalized(mut self) -> Accounts {
        let primary = self
            .list
            .iter()
            .find(|account| account.is_primary())
            .cloned()
            .unwrap_or_else(Account::primary);
        let mut seen = std::collections::HashSet::new();
        let extra: Vec<Account> = self
            .list
            .into_iter()
            .filter(|account| !account.is_primary() && is_safe_id(&account.id))
            .filter(|account| seen.insert(account.id.clone()))
            .collect();
        self.list = std::iter::once(primary).chain(extra).collect();
        self.removed.retain(|id| is_safe_id(id) && id != PRIMARY_ID);
        if self
            .focused
            .as_deref()
            .is_some_and(|id| self.get(id).is_none())
        {
            self.focused = None;
        }
        self
    }

    pub fn get(&self, id: &str) -> Option<&Account> {
        self.list.iter().find(|account| account.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Account> {
        self.list.iter_mut().find(|account| account.id == id)
    }

    pub fn has_several(&self) -> bool {
        self.list.len() > 1
    }

    /// Adds an account with a fresh id and port and returns it. Ids and ports of removed
    /// accounts are not reused until their folders are gone.
    pub fn add(&mut self) -> Account {
        let taken = |number: u32| {
            let id = format!("{ID_PREFIX}{number}");
            self.get(&id).is_some() || self.removed.contains(&id)
        };
        let number = (2..).find(|number| !taken(*number)).unwrap_or(2);
        let ports: Vec<u16> = self
            .list
            .iter()
            .filter_map(|account| account.port)
            .collect();
        let port = (FIRST_EXTRA_PORT..)
            .find(|port| !ports.contains(port))
            .unwrap_or(FIRST_EXTRA_PORT);
        let account = Account {
            id: format!("{ID_PREFIX}{number}"),
            port: Some(port),
            color: self
                .unused_color(self.theme_colour_in_use().then(crate::theme::scheme_accent))
                .map(|color| color.id.to_owned()),
            ..Account::primary()
        };
        self.list.push(account.clone());
        account
    }

    /// Takes an added account out of the list; its folders go on the next start.
    pub fn remove(&mut self, id: &str) -> bool {
        if id == PRIMARY_ID || self.get(id).is_none() {
            return false;
        }
        self.list.retain(|account| account.id != id);
        if !self.removed.iter().any(|removed| removed == id) {
            self.removed.push(id.to_owned());
        }
        if self.focused.as_deref() == Some(id) {
            self.focused = None;
        }
        true
    }

    /// The account signed in as `user_id` other than `except`, which makes `except` a duplicate.
    pub fn other_with_user(&self, user_id: &str, except: &str) -> Option<&Account> {
        self.list.iter().find(|account| {
            account.id != except
                && account
                    .user_id
                    .as_deref()
                    .is_some_and(|known| known.eq_ignore_ascii_case(user_id))
        })
    }

    /// An account without its own colour shows the colour scheme's accent.
    fn theme_colour_in_use(&self) -> bool {
        self.list.iter().any(|account| account.color().is_none())
    }

    /// The first colour no account has, and not one that looks like `avoid` (the scheme
    /// accent an account without its own colour shows), so two accounts never look alike.
    fn unused_color(&self, avoid: Option<u32>) -> Option<AccountColor> {
        let free = |color: &AccountColor| {
            !self
                .list
                .iter()
                .any(|account| account.color.as_deref() == Some(color.id))
        };
        COLORS
            .into_iter()
            .find(|color| free(color) && avoid.is_none_or(|avoid| !looks_alike(color.rgb, avoid)))
            .or_else(|| COLORS.into_iter().find(free))
    }

    /// Deletes the folders and browser profiles of removed accounts. Run before any browser starts.
    pub fn delete_removed(&mut self, root: &Path, profile_dir: impl Fn(&str) -> Option<PathBuf>) {
        self.removed.retain(|id| {
            let account = Account {
                id: id.clone(),
                ..Account::primary()
            };
            let folder = account.data_dir(root);
            let folder_gone = remove_dir(&folder);
            let profile_gone = profile_dir(id).is_none_or(|profile| remove_dir(&profile));
            !(folder_gone && profile_gone)
        });
    }
}

/// Two colours a glance cannot tell apart in a list marker: close in every channel.
fn looks_alike(first: u32, second: u32) -> bool {
    const CLOSE: i32 = 72;
    [16, 8, 0].into_iter().all(|shift| {
        let channel = |rgb: u32| ((rgb >> shift) & 0xff) as i32;
        (channel(first) - channel(second)).abs() <= CLOSE
    })
}

fn remove_dir(path: &Path) -> bool {
    match std::fs::remove_dir_all(path) {
        Ok(()) => true,
        Err(error) => error.kind() == std::io::ErrorKind::NotFound,
    }
}

/// Ids name folders and browser profiles: lowercase letters, digits and dashes only.
fn is_safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 32
        && id.chars().all(|character| {
            character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-'
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_file_is_the_first_account_alone_at_the_old_paths() {
        let directory = tempfile::tempdir().unwrap();
        let accounts = Accounts::load(&directory.path().join(ACCOUNTS_FILE));
        assert_eq!(accounts.list, vec![Account::primary()]);
        let primary = &accounts.list[0];
        assert_eq!(primary.data_dir(Path::new("/data")), PathBuf::from("/data"));
        assert_eq!(
            primary.profile_name("rusty-teams-chrome"),
            "rusty-teams-chrome"
        );
        assert_eq!(primary.port, None);
    }

    #[test]
    fn an_added_account_gets_its_own_folder_profile_port_and_colour() {
        let mut accounts = Accounts::default();
        let second = accounts.add();
        let third = accounts.add();
        assert_eq!(second.id, "account-2");
        assert_eq!(third.id, "account-3");
        assert_eq!(
            second.data_dir(Path::new("/data")),
            PathBuf::from("/data/accounts/account-2")
        );
        assert_eq!(
            second.profile_name("rusty-teams-chrome"),
            "rusty-teams-chrome-account-2"
        );
        assert_ne!(second.port, third.port);
        assert!(second.color.is_some());
        assert_ne!(second.color, third.color);
    }

    #[test]
    fn a_removed_account_keeps_its_id_until_its_folders_are_gone() {
        let directory = tempfile::tempdir().unwrap();
        let mut accounts = Accounts::default();
        let second = accounts.add();
        let folder = second.data_dir(directory.path());
        std::fs::create_dir_all(&folder).unwrap();
        assert!(accounts.remove(&second.id));
        assert!(!accounts.remove(PRIMARY_ID));
        assert_eq!(accounts.add().id, "account-3");
        accounts.delete_removed(directory.path(), |_| None);
        assert!(!folder.exists());
        assert!(accounts.removed.is_empty());
    }

    #[test]
    fn unsafe_ids_and_a_missing_first_account_are_repaired_on_load() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(ACCOUNTS_FILE);
        std::fs::write(
            &path,
            r#"{"list":[{"id":"../evil"},{"id":"account-2"},{"id":"account-2"}],"focused":"gone","removed":["primary","../x"]}"#,
        )
        .unwrap();
        let accounts = Accounts::load(&path);
        let ids: Vec<&str> = accounts
            .list
            .iter()
            .map(|account| account.id.as_str())
            .collect();
        assert_eq!(ids, vec![PRIMARY_ID, "account-2"]);
        assert_eq!(accounts.focused, None);
        assert!(accounts.removed.is_empty());
    }

    #[test]
    fn a_new_colour_never_looks_like_the_theme_colour_another_account_shows() {
        let accounts = Accounts::default();
        // The Teams scheme accent is a blue-violet; "blue" would look the same beside it.
        let teams_accent = 0x5b5fc7;
        assert!(looks_alike(color_by_id("blue").unwrap().rgb, teams_accent));
        let picked = accounts.unused_color(Some(teams_accent)).unwrap();
        assert!(!looks_alike(picked.rgb, teams_accent));
        assert_eq!(accounts.unused_color(None).unwrap().id, "blue");
    }

    #[test]
    fn the_same_user_in_another_account_is_a_duplicate() {
        let mut accounts = Accounts::default();
        accounts.list[0].user_id = Some("AAAA".into());
        let second = accounts.add();
        assert!(accounts.other_with_user("aaaa", &second.id).is_some());
        assert!(accounts.other_with_user("aaaa", PRIMARY_ID).is_none());
    }
}
