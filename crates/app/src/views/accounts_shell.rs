//! The main window's root with several accounts: one shell per account, the focused one shown.
//!
//! Every account's shell exists from the start, so each keeps its own open chat, scroll position
//! and notifications while another account is shown.
use gpui_kit::*;

use super::shell::{AppShell, OpenTarget, Startup};
use crate::workspace::{Workspace, WorkspaceEvent};

pub struct AccountsShell {
    workspace: Entity<Workspace>,
    shells: Vec<(String, Entity<AppShell>)>,
    _subscription: Subscription,
}

impl AccountsShell {
    pub fn new(
        workspace: Entity<Workspace>,
        open_target: Option<OpenTarget>,
        startup: Startup,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focused_id = workspace.read(cx).focused_id().to_owned();
        let entries: Vec<(String, Entity<crate::app_state::AppState>)> = workspace
            .read(cx)
            .entries()
            .iter()
            .map(|entry| (entry.account.id.clone(), entry.state.clone()))
            .collect();
        // The command line (open target, switcher, composer text) applies to the focused account.
        let mut first_open = Some((open_target, startup));
        let mut shells = Vec::with_capacity(entries.len());
        for (account_id, state) in entries {
            let (target, startup) = if account_id == focused_id {
                first_open.take().unwrap_or_default()
            } else {
                Default::default()
            };
            let shell = cx.new(|cx| AppShell::new(state, target, startup, window, cx));
            shells.push((account_id, shell));
        }
        let subscription = cx.subscribe_in(
            &workspace,
            window,
            |this, _, event: &WorkspaceEvent, window, cx| match event {
                WorkspaceEvent::Focused => {
                    this.apply_account_look(cx);
                    this.focus_shown(window, cx);
                    cx.notify();
                }
                WorkspaceEvent::Changed => {
                    this.add_missing_shells(window, cx);
                    this.apply_account_look(cx);
                    cx.notify();
                }
            },
        );
        let this = AccountsShell {
            workspace,
            shells,
            _subscription: subscription,
        };
        this.focus_shown(window, cx);
        this
    }

    fn shown(&self, cx: &App) -> Option<&Entity<AppShell>> {
        let focused = self.workspace.read(cx).focused_id();
        self.shells
            .iter()
            .find(|(account_id, _)| account_id == focused)
            .or_else(|| self.shells.first())
            .map(|(_, shell)| shell)
    }

    fn focus_shown(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(shell) = self.shown(cx).cloned() {
            shell.update(cx, |shell, cx| shell.focus(window, cx));
        }
    }

    /// The focused account's appearance and colour: its own theme while its conversations show.
    fn apply_account_look(&self, cx: &mut Context<Self>) {
        let workspace = self.workspace.read(cx);
        let Some(state) = workspace.focused_state() else {
            return;
        };
        let accent = workspace
            .focused_account()
            .and_then(app_base::accounts::Account::color)
            .map(|color| color.rgb);
        let store = state.read(cx).store.clone();
        crate::active_appearance::switch_account(&store, accent, cx);
    }

    fn add_missing_shells(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let missing: Vec<(String, Entity<crate::app_state::AppState>)> = self
            .workspace
            .read(cx)
            .entries()
            .iter()
            .filter(|entry| !self.shells.iter().any(|(id, _)| *id == entry.account.id))
            .map(|entry| (entry.account.id.clone(), entry.state.clone()))
            .collect();
        for (account_id, state) in missing {
            let shell = cx.new(|cx| AppShell::new(state, None, Startup::default(), window, cx));
            self.shells.push((account_id, shell));
        }
        self.focus_shown(window, cx);
    }
}

impl Render for AccountsShell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().children(self.shown(cx).cloned())
    }
}
