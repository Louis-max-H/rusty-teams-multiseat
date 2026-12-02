//! The chat list with several accounts (ADR 0026): an account filter at the top, and in the
//! chats section the chats of every account mixed by time, each with a bar in its account's
//! colour. Picking one account in the filter lists that account alone, as Teams does.
use chrono::{DateTime, Utc};

use super::*;
use crate::views::status_menu::{account_color, account_dot, account_short_label};
use crate::workspace::Workspace;

/// Recent chats listed per other account; unread ones are listed even when older.
const OTHER_ACCOUNT_RECENT: usize = 12;
const FILTER_ROW_HEIGHT: f32 = 36.;
const MARKER_WIDTH: f32 = 3.;

pub(super) struct OtherAccount {
    id: String,
    color: Hsla,
    state: Entity<AppState>,
    /// Recent and unread chats with their last activity, newest first.
    items: Vec<(Option<DateTime<Utc>>, ChatItem)>,
}

/// One row of the mixed chats section: a chat of the shown account or of another one.
pub(super) enum MixedRow<'a> {
    Own(&'a ChatItem),
    Other(&'a OtherAccount, &'a ChatItem),
}

impl MixedRow<'_> {
    pub(super) fn item(&self) -> &ChatItem {
        match self {
            MixedRow::Own(item) | MixedRow::Other(_, item) => item,
        }
    }
}

/// The shown account's chats of a section and the other accounts' chats, newest first.
/// `own_time` gives a shown chat's last activity.
pub(super) fn mixed_rows<'a>(
    own: &'a [ChatItem],
    others: &'a [OtherAccount],
    own_time: impl Fn(&str) -> Option<DateTime<Utc>>,
) -> Vec<MixedRow<'a>> {
    let mut rows: Vec<(Option<DateTime<Utc>>, MixedRow<'a>)> = own
        .iter()
        .map(|item| (own_time(&item.id), MixedRow::Own(item)))
        .chain(others.iter().flat_map(|account| {
            account
                .items
                .iter()
                .map(move |(time, item)| (*time, MixedRow::Other(account, item)))
        }))
        .collect();
    // Stable, so the shown account's own order stays among chats of the same time.
    rows.sort_by_key(|(time, _)| std::cmp::Reverse(*time));
    rows.into_iter().map(|(_, row)| row).collect()
}

impl SidebarView {
    /// The other accounts to list below this one's chats; empty when one account is filtered.
    pub(super) fn other_accounts(&self, cx: &App) -> Vec<OtherAccount> {
        let Some(workspace) = Workspace::handle(cx) else {
            return Vec::new();
        };
        let workspace = workspace.read(cx);
        if !workspace.has_several() || workspace.filter().is_some() {
            return Vec::new();
        }
        let own_id = self.state.read(cx).account_id.clone();
        workspace
            .entries()
            .iter()
            .filter(|entry| entry.account.id != own_id)
            .map(|entry| {
                let state = entry.state.read(cx);
                let input = SectionInput {
                    chats: &state.sidebar.chats,
                    directory: &state.directory,
                    collapsed: &state.collapsed,
                    expanded_lists: &state.expanded_lists,
                    typing: &state.typing,
                    now: Utc::now(),
                    offset: app_base::format::Zone::Local,
                };
                let mut chats: Vec<&store::ChatRecord> = state
                    .sidebar
                    .chats
                    .iter()
                    .filter(|chat| !chat.muted)
                    .collect();
                chats.sort_by_key(|chat| {
                    std::cmp::Reverse(chat.preview_at.or(chat.last_message_at))
                });
                let items = chats
                    .iter()
                    .enumerate()
                    .filter(|(index, chat)| *index < OTHER_ACCOUNT_RECENT || chat.unread)
                    .map(|(_, chat)| {
                        (
                            chat.preview_at.or(chat.last_message_at),
                            crate::sidebar_model::chat_item(chat, &input, None),
                        )
                    })
                    .collect();
                OtherAccount {
                    id: entry.account.id.clone(),
                    color: account_color(&entry.account),
                    state: entry.state.clone(),
                    items,
                }
            })
            .collect()
    }

    /// The bar colour for this account's own rows, when several accounts share the list.
    pub(super) fn own_account_marker(&self, cx: &App) -> Option<Hsla> {
        crate::views::status_menu::account_marker(&self.state.read(cx).account_id, cx)
    }

    /// "All accounts" and one chip per account, shown only with several accounts.
    pub(super) fn account_filter_row(&self, cx: &App) -> Option<(AnyElement, f32)> {
        let workspace = Workspace::handle(cx)?;
        let (chips, filter) = {
            let read = workspace.read(cx);
            if !read.has_several() {
                return None;
            }
            let chips: Vec<(Option<String>, String, Option<Hsla>)> =
                std::iter::once((None, tr("accounts.all"), None))
                    .chain(read.entries().iter().map(|entry| {
                        (
                            Some(entry.account.id.clone()),
                            account_short_label(&entry.account),
                            Some(account_color(&entry.account)),
                        )
                    }))
                    .collect();
            (chips, read.filter().map(str::to_owned))
        };
        let row = h_flex()
            .id("account-filter")
            .h(px(FILTER_ROW_HEIGHT))
            .flex_none()
            .mx(px(12.))
            .gap(px(6.))
            .items_center()
            .overflow_x_scroll()
            .children(
                chips
                    .into_iter()
                    .enumerate()
                    .map(|(index, (id, label, color))| {
                        let selected = id == filter;
                        let workspace = workspace.clone();
                        h_flex()
                            .id(("account-filter-chip", index))
                            .flex_none()
                            .max_w(px(160.))
                            .h(px(24.))
                            .px(px(10.))
                            .gap(px(6.))
                            .items_center()
                            .rounded_full()
                            .cursor_pointer()
                            .text_size(px(12.))
                            .when(selected, |chip| {
                                chip.bg(theme::surface_raised())
                                    .text_color(theme::text())
                                    .font_weight(FontWeight::SEMIBOLD)
                            })
                            .when(!selected, |chip| {
                                chip.text_color(theme::text_soft())
                                    .hover(|chip| chip.bg(theme::row_hover()))
                            })
                            .when_some(color, |chip, color| chip.child(account_dot(color)))
                            .child(div().min_w_0().truncate().child(label))
                            .on_click(move |_, _, cx| {
                                let id = id.clone();
                                workspace.update(cx, |workspace, cx| workspace.set_filter(id, cx));
                            })
                    }),
            );
        Some((row.into_any_element(), FILTER_ROW_HEIGHT))
    }

    /// A chat of another account: its colour on the edge, and a click shows that account with the chat open.
    pub(super) fn other_account_row(
        &self,
        account: &OtherAccount,
        item: &ChatItem,
        compact: bool,
        cx: &App,
    ) -> AnyElement {
        let directory = &account.state.read(cx).directory;
        let unread = item.unread.is_unread();
        let avatar_size = if compact { 20. } else { AVATAR_SIZE };
        let avatar = spec_avatar(directory, &item.avatar, avatar_size, theme::surface());
        let avatar = match item.presence_user.as_deref() {
            Some(user_id) => with_presence(
                avatar,
                directory.presence_of(user_id),
                avatar_size,
                theme::surface(),
            )
            .into_any_element(),
            None => avatar,
        };
        let name = div()
            .flex_1()
            .min_w_0()
            .truncate()
            .text_size(px(14.))
            .font_weight(if unread {
                FontWeight::BOLD
            } else {
                FontWeight::NORMAL
            })
            .text_color(theme::text())
            .child(item.title.clone());
        let time = div()
            .flex_none()
            .text_size(px(11.))
            .text_color(if unread {
                account.color
            } else {
                theme::text_muted()
            })
            .child(item.time_label.clone());
        let title = h_flex()
            .flex_1()
            .min_w_0()
            .gap(px(8.))
            .items_baseline()
            .child(name)
            .child(time);
        // Another account's unread marker keeps that account's colour, not the shown one's accent.
        let marker = unread_marker(item.unread, item.muted).map(|marker| {
            if item.muted {
                marker
            } else {
                marker.bg(account.color)
            }
        });
        let lines = if compact {
            h_flex()
                .flex_1()
                .min_w_0()
                .gap(px(8.))
                .items_center()
                .child(title)
                .children(marker)
                .into_any_element()
        } else {
            let preview = preview_text(&item.preview).map(|(text, italic)| {
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(12.5))
                    .when(italic, |preview| preview.italic())
                    .text_color(if unread {
                        theme::text_strong()
                    } else {
                        theme::text_muted()
                    })
                    .child(text)
            });
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(px(2.))
                .child(title)
                .child(
                    h_flex()
                        .h(px(18.))
                        .gap(px(8.))
                        .items_center()
                        .child(preview.unwrap_or_else(|| div().flex_1()))
                        .children(marker),
                )
                .into_any_element()
        };
        let account_id = account.id.clone();
        let chat_id = item.id.clone();
        h_flex()
            .id(SharedString::from(format!(
                "other-chat-{}-{}",
                account.id, item.id
            )))
            .relative()
            .mx(px(6.))
            .h(px(chat_row_height(compact)))
            .flex_none()
            .px(px(10.))
            .gap(px(12.))
            .items_center()
            .rounded(px(8.))
            .cursor_pointer()
            .hover(|row| row.bg(theme::row_hover()))
            .child(account_bar(account.color))
            .child(avatar)
            .child(lines)
            .on_click(move |_, _, cx| {
                if let Some(workspace) = Workspace::handle(cx) {
                    let selection = Selection::Chat(chat_id.clone());
                    let account_id = account_id.clone();
                    workspace.update(cx, |workspace, cx| {
                        workspace.open_in(&account_id, selection, cx)
                    });
                }
            })
            .into_any_element()
    }
}

/// The bar on a chat row's left edge in its account's colour.
pub(super) fn account_bar(color: Hsla) -> Div {
    div()
        .absolute()
        .left_0()
        .top(px(10.))
        .bottom(px(10.))
        .w(px(MARKER_WIDTH))
        .rounded_full()
        .bg(color)
}
