---
status: proposed
date: 2026-12-01
superseded-by:
---

# ADR 0026: Several work accounts in one window

## Context

Some people have more than one work or school account, often in different tenants. Rusty Teams signed in one Microsoft identity per process:
- One browser profile holds the MSAL session (ADR 0003), and `fetch.js` uses only MSAL's active account.
- The store, engine and `AppState` existed once.

Guest orgs (ADR 0017) are one identity in several tenants and do not help here.

Teams lets you add more accounts but shows only one at a time. Users asked to see the chats of both accounts in one window at once.

Options were:
- several MSAL accounts in one browser profile, picking tokens by `homeAccountId`
- one browser profile per account
- one process per account, which is blocked by the single-instance lock and gives two windows

On the app side, the options were:
- split `AppState` into per-account parts, which touches more than 400 call sites in the views
- keep one whole `AppState` per account

## Decision

- **One browser profile per account.**
  - The first account keeps `rusty-teams-chrome` / `rusty-teams-firefox` and port 9222.
  - Each added account gets `<profile>-account-<n>` and a port from 9300 up.
  - Several accounts in one profile were rejected: the Teams tab keeps only MSAL's active account alive, and Teams' own account switch rewrites `active-account-filters` under the app.
- **Data on disk without a migration.**
  - The first account keeps today's paths (`cache.sqlite3`, `orgs.json`).
  - An added account lives under `accounts/account-<n>/` with its own cache and `orgs.json`.
  - `accounts.json` beside the caches lists the accounts: id, name, email, object id, colour and port, plus the account shown last.
  - A removed account's folders and profile are deleted on the next start, before any browser runs.
- **One whole state per account.**
  - Each account runs its own backend: session, sync engine, realtime socket, presence registration and call registration.
  - Each account has its own `AppState` and its own shell of views.
  - A `Workspace` holds them and knows which account is focused. The window shows the focused account's shell and switches in place, without a restart, so each account keeps its open chat and scroll position.
- **Chat list.**
  - The focused account's favourites and own sections stay as Teams shows them.
  - The chats section mixes every account's chats by time: the focused account's chats, plus each other account's recent and unread ones.
  - With several accounts, every chat row has a bar in its account's colour.
  - A click on another account's chat shows that account with the chat open. The mixed list looks the same from either account.
  - Filter chips at the top: "All accounts" and one chip per account. A single account shows exactly the Teams list.
- **Colour and theme per account.**
  - An account can have a colour, picked in the account menu or in Settings > Accounts.
  - The colour shows in the chat row bars, the toast edge, the border of the message box, and the window accent while the account's conversations are shown.
  - Each account's cache keeps its own appearance settings.
- **Settings.**
  - Settings > Accounts adds accounts, picks their colour and removes them. Removing an account restarts the app.
  - Per-account sections (Notifications, Appearance, Chats, Calls, Calendar, Calendar accounts) show an account picker.
  - Settings Teams knows still go to that account's Teams service.
  - App-wide settings live in the first account's cache: language, updates, diagnostics, quit question and browser for links.
- **Notifications.**
  - Every account's notification centre runs.
  - With several accounts, toasts have an edge in the account's colour, and a click focuses that account.
  - The tray, window icon and badge belong to the first account's centre; the badge counts every account.
  - Stacks of two accounts keep out of each other's way.
- **Duplicates and personal accounts.**
  - The same user signed in twice keeps the older account; the new one is removed with a notice.
  - Personal accounts get the refusal of ADR 0025.
- **Guest orgs stay per account.** An account switches between its own orgs by restart, as in ADR 0017. Guest org sign-in windows stay with the first account.
- **Agents and MCP tools act on the first account.**

## Consequences

- **Deviation from "Content of a screen" in `GUARDRAILS.md`:** Teams never shows two accounts in one list. Mixing other accounts' chats into the chats section is an own feature. The account filter keeps it additive, because picking one account gives the Teams list.
- **Cost:** each added account runs one more headless browser, a few hundred MB, and its own sockets.
- **Process-wide state is now keyed by account:**
  - directory lookups in `teams-core` `native/source.rs`, keyed by `Session::directory_scope`
  - presence endpoint unregistration
  - the added accounts' browsers in `linux_browser.rs`
- **Calls:** only one call is active at a time, whichever account it belongs to. Both accounts ring.
- **Windows:** added accounts are not started yet. Each would need its own WebView2 host and user data folder, and that has not been built or run on Windows. The Add account entry is hidden there.
- **Not covered yet:**
  - calls in two accounts at once
  - quick view and search across accounts
  - guest org sign-in windows of an added account
  - the account name in Linux desktop notifications, which show no colour edge
