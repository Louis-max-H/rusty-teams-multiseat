//! Settings > Accounts: the work accounts signed in side by side, their colours, adding and
//! removing (ADR 0026). Everything here stays on this computer; nothing goes to the Teams account.
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::{WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::rows::{Choice, ROW_INSET, caption, row, select_with_width, text_button, titled};
use crate::i18n::tr;
use crate::theme;
use crate::views::status_menu::{account_color, account_dot, account_label};
use crate::workspace::Workspace;

const COLOR_SELECT_WIDTH: f32 = 160.;

fn color_label(id: Option<&str>) -> String {
    match id {
        Some(id) => tr(&format!("accounts.color_{id}")),
        None => tr("accounts.color_default"),
    }
}

pub fn render(cx: &App) -> Div {
    let Some(workspace) = Workspace::handle(cx) else {
        return v_flex();
    };
    let (rows, demo) = {
        let read = workspace.read(cx);
        let rows: Vec<(app_base::accounts::Account, bool)> = read
            .entries()
            .iter()
            .map(|entry| (entry.account.clone(), entry.account.id == read.focused_id()))
            .collect();
        let demo = read
            .focused_state()
            .is_some_and(|state| state.read(cx).mode.demo);
        (rows, demo)
    };
    let can_add = cfg!(any(target_os = "linux", target_os = "macos")) && !demo;
    v_flex()
        .w_full()
        .child(
            div()
                .px(px(ROW_INSET))
                .pt(px(4.))
                .text_size(px(12.))
                .text_color(theme::text_muted())
                .child(tr("accounts.intro")),
        )
        .child(caption(tr("accounts.nav")))
        .children(
            rows.into_iter()
                .map(|(account, focused)| account_row(&workspace, account, focused, demo)),
        )
        .when(can_add, |page| {
            let workspace = workspace.clone();
            page.child(div().px(px(ROW_INSET)).pt(px(12.)).child(
                text_button("settings-accounts-add", tr("accounts.add")).on_click(
                    move |_, _, cx| {
                        workspace.update(cx, |workspace, cx| workspace.add_account(cx));
                    },
                ),
            ))
        })
}

fn account_row(
    workspace: &Entity<Workspace>,
    account: app_base::accounts::Account,
    focused: bool,
    demo: bool,
) -> Div {
    let detail = if account.is_primary() {
        tr("accounts.first")
    } else {
        String::new()
    };
    let detail = match (account.email.is_empty(), account.name.is_empty()) {
        (false, false) if account.label() != account.name => {
            if detail.is_empty() {
                account.name.clone()
            } else {
                format!("{} · {detail}", account.name)
            }
        }
        _ => detail,
    };
    let color_choices: Vec<Choice> = std::iter::once(None)
        .chain(
            app_base::accounts::COLORS
                .iter()
                .map(|color| Some(color.id)),
        )
        .map(|color_id| {
            let workspace = workspace.clone();
            let account_id = account.id.clone();
            Choice::new(
                color_label(color_id),
                account.color.as_deref() == color_id,
                move |cx| {
                    workspace.update(cx, |workspace, cx| {
                        workspace.set_color(&account_id, color_id, cx)
                    });
                },
            )
        })
        .collect();
    let remove = (!account.is_primary() && !demo).then(|| {
        let workspace = workspace.clone();
        let account_id = account.id.clone();
        let label = account_label(&account);
        text_button(
            SharedString::from(format!("settings-accounts-remove-{}", account.id)),
            tr("accounts.remove"),
        )
        .on_click(move |_, window, cx| {
            confirm_remove(
                workspace.clone(),
                account_id.clone(),
                label.clone(),
                window,
                cx,
            )
        })
    });
    row()
        .child(account_dot(account_color(&account)))
        .child(
            titled(account_label(&account), detail, theme::text_muted())
                .when(focused, |title| title.font_weight(FontWeight::SEMIBOLD)),
        )
        .child(
            h_flex()
                .flex_none()
                .gap(px(8.))
                .items_center()
                .child(select_with_width(
                    SharedString::from(format!("settings-accounts-color-{}", account.id)),
                    color_label(account.color.as_deref()),
                    COLOR_SELECT_WIDTH,
                    false,
                    color_choices,
                ))
                .children(remove),
        )
}

fn confirm_remove(
    workspace: Entity<Workspace>,
    account_id: String,
    label: String,
    window: &mut Window,
    cx: &mut App,
) {
    window.open_alert_dialog(cx, move |alert, _, _| {
        let (workspace, account_id) = (workspace.clone(), account_id.clone());
        let cancel = Button::new("remove-account-cancel")
            .label(tr("common.cancel"))
            .on_click(|_, window, cx| window.close_dialog(cx));
        let remove = Button::new("remove-account-confirm")
            .label(tr("accounts.remove"))
            .danger()
            .on_click(move |_, window, cx| {
                window.close_dialog(cx);
                workspace.update(cx, |workspace, cx| {
                    workspace.remove_account(&account_id, cx)
                });
            });
        alert
            .title(tr("accounts.remove_title").replace("%{account}", &label))
            .description(tr("accounts.remove_body"))
            .footer(DialogFooter::new().child(cancel).child(remove))
            .on_ok(|_, _, _| false)
    });
}
