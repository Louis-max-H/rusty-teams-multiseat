//! A second demo account for `--demo`: a small consulting tenant beside the main demo company,
//! so the account list, markers and theme switch can be seen without a real account.
use chrono::{DateTime, Utc};
use store::{ChatRecord, MemberRecord, MessageRecord, Store};

use crate::app_state::AppState;
use crate::data::Person;
use crate::demo::at;

pub const ACCOUNT_ID: &str = "account-2";
pub const USER_ID: &str = "demo-second-me";
pub const USER_NAME: &str = "Alex Rivera";
pub const USER_EMAIL: &str = "alex.rivera@northwind-consulting.example";
pub const COLOR: &str = "green";
const SAM_ID: &str = "demo-second-sam";
const NOOR_ID: &str = "demo-second-noor";
const KAI_ID: &str = "demo-second-kai";

struct DemoChat {
    id: &'static str,
    kind: &'static str,
    title: &'static str,
    members: &'static [(&'static str, &'static str)],
    time: DateTime<Utc>,
    unread: bool,
    preview: (&'static str, &'static str, &'static str),
}

fn chats() -> Vec<DemoChat> {
    vec![
        DemoChat {
            id: "demo-second-chat-sam",
            kind: "oneOnOne",
            title: "Sam Okafor",
            members: &[(USER_ID, USER_NAME), (SAM_ID, "Sam Okafor")],
            time: at(0, 13, 40),
            unread: true,
            preview: (
                SAM_ID,
                "Sam Okafor",
                "Can you send the workshop slides before 3?",
            ),
        },
        DemoChat {
            id: "demo-second-chat-kickoff",
            kind: "group",
            title: "Client kickoff",
            members: &[
                (USER_ID, USER_NAME),
                (NOOR_ID, "Noor Haddad"),
                (KAI_ID, "Kai Brandt"),
            ],
            time: at(0, 11, 5),
            unread: false,
            preview: (NOOR_ID, "Noor Haddad", "Agenda is in the shared folder."),
        },
        DemoChat {
            id: "demo-second-chat-kai",
            kind: "oneOnOne",
            title: "Kai Brandt",
            members: &[(USER_ID, USER_NAME), (KAI_ID, "Kai Brandt")],
            time: at(1, 17, 20),
            unread: false,
            preview: (USER_ID, USER_NAME, "Thanks, see you Thursday."),
        },
    ]
}

/// Fills the second demo account's cache: a few chats with messages.
pub fn seed(store: &Store) {
    let records: Vec<ChatRecord> = chats()
        .into_iter()
        .map(|chat| ChatRecord {
            id: chat.id.to_owned(),
            kind: chat.kind.to_owned(),
            title: if chat.kind == "oneOnOne" {
                String::new()
            } else {
                chat.title.to_owned()
            },
            member_summary: chat.title.to_owned(),
            last_message_at: Some(chat.time),
            unread: chat.unread,
            members: chat
                .members
                .iter()
                .map(|(user_id, name)| MemberRecord {
                    user_id: Some((*user_id).to_owned()),
                    display_name: (*name).to_owned(),
                })
                .collect(),
            last_message_preview: Some(chat.preview.2.to_owned()),
            last_message_sender_id: Some(chat.preview.0.to_owned()),
            last_message_sender_name: Some(chat.preview.1.to_owned()),
            ..Default::default()
        })
        .collect();
    let _ = store.upsert_chats(&records);
    let messages: Vec<MessageRecord> = chats()
        .into_iter()
        .map(|chat| MessageRecord {
            conversation_id: chat.id.to_owned(),
            message_id: format!("{}-1", chat.id),
            sender_id: Some(chat.preview.0.to_owned()),
            sender_name: Some(chat.preview.1.to_owned()),
            created_at: chat.time,
            body_html: format!("<p>{}</p>", chat.preview.2),
            attachments_json: "[]".to_owned(),
            reactions_json: "[]".to_owned(),
            mentions_json: "[]".to_owned(),
            links_json: "[]".to_owned(),
            ..Default::default()
        })
        .collect();
    let _ = store.upsert_messages(&messages);
}

/// The second demo account's identity, set once its state exists.
pub fn seed_directory(state: &mut AppState) {
    state.own_email = USER_EMAIL.to_owned();
    state.directory.me = Some(Person {
        user_id: USER_ID.to_owned(),
        display_name: USER_NAME.to_owned(),
    });
}
