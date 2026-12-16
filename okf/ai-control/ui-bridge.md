---
type: Design
title: UI bridge - the AI reads and drives the web client without HTML
description: Requirements AIC-01..07, the UI action registry, the test-env bridge and the MCP driver on top of it; decisions and red-team.
tags: [ai-control, mcp, ui, registry, testing]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-09T07:40:00Z }
sources:
  - id: owner-0718
    resource: project thread "Build MCP control of web client", 2026-12-09 07:18 UTC (owner)
    title: "eine Schnittstelle, womit du mit der Webseite interagieren kannst ... welche Buttons aktuell für die Interaktion freigegeben sind oder welche eben gesperrt sind ... ohne aber HTML analysieren zu müssen"
---

Markers: **[E]** owner, **[D]** Claude under the owner's delegation of
2026-12-08, **[U]** not enforced by a check yet.

# Requirements [E] ([owner-0718])

| ID | Requirement | Issue | Check |
|---|---|---|---|
| AIC-01 | The AI reads the current state of the web client (page, actions, fields, messages) through a defined interface, without parsing HTML | #188, #189 | `resources/js/ui/raw-controls.test.ts`, `bridge.test.ts`, `e2e/tests/ui-bridge.spec.ts` (registry and DOM agree on every page) |
| AIC-02 | For every action the AI sees whether it is enabled or disabled, and why | #188 | `registry.test.ts` (no disabled action without reason) |
| AIC-03 | The AI presses actions and fills fields through the interface and reads the resulting state | #189, #190 | `bridge.test.ts` (refusals never click), `ui-bridge.spec.ts` (sign-in, search, switch through the bridge) |
| AIC-04 | Playwright only to look at the page (screenshots) | #190 | `e2e/tests/driver.spec.ts` (fixed tool list, no selector or script tool, screenshot is an image) |
| AIC-05 | Recurring flows as replayable scenarios, runnable in parallel against the app | #191 | [U] until #191 |
| AIC-06 | UX metrics, researched, evaluated by tooling ([UX metrics](/ai-control/ux-metrics.md)) | #192 | [U] until #192 |
| AIC-07 | Claude draws the conclusions and turns them into work (issues) | #193 | [U] until #193 |
| AIC-08 | The same control without a browser, token-cheap state (owner 2026-12-14) | - | [Headless control](/ai-control/headless.md) |
| AIC-09 | Click paths as tests and metrics, CI gates from UX standards (owner 2026-12-14) | - | [UX standards](/ai-control/ux-standards.md) |

All of it exists only in test environments (S6, AC-Q1).

# Design

Three layers, each one pull request or more (parent issue #187):

1. **UI action registry (production code, #188).** Every interactive
   control is built from `resources/js/ui/controls.tsx`: `ActionButton`,
   `ActionLink` (Inertia), `ActionAnchor` (full page load), `Field`. Each
   registers `{id, label, kind, disabledReason, on, href}` (fields:
   `{id, label, type, required, error}`) in `uiRegistry`. The DOM
   `disabled` attribute is derived from `disabledReason`, so the registry
   and the page cannot disagree. A disabled control without a reason is
   impossible: there is no `disabled` prop, only `disabledReason`, and an
   empty reason throws.
2. **Test-env bridge (#189).** Only when the client is built with
   `VITE_TEST_ENV=1`: `window.__ulbUi` with `state()`, `press(id)`,
   `fill(id, value)`, `waitIdle()`. `state()` adds what only the browser
   knows: visibility of each control, field values, `role=status`/`alert`
   messages, open dialogs, Inertia busy flag, page component and URL.
   `press` clicks the registered element itself (real event path), only
   when it is enabled and visible.
3. **MCP driver (#190).** `e2e/driver/` hosts a headless Chromium
   through Playwright and calls only the bridge's fixed functions; the
   agent never sends selectors or JavaScript. Playwright is used directly
   only for `screenshot` (AIC-04).

## IDs

`<area>.<name>` or `<area>.<name>:<key>` for one item of a list
(`references.unlink:WI-12`, `shell.nav:assigned`). The same ID mounted
twice gets `~2`, `~3` in mount order (a badge that appears twice in a
text). IDs are part of the contract of scenarios (#191): renaming one is a
breaking change of every scenario that uses it.

# Use

1. App with the test-env client: `VITE_TEST_ENV=1 npm run build`, then
   `cargo run` (Postgres running, migrated).
2. Claude Code picks up `.mcp.json` (server `ulb-ui`, `node
   e2e/driver/main.ts`, needs `npm ci --prefix e2e`). `ULB_DRIVER_HEADED=1`
   opens a visible browser (AC-Q4).
3. Tools in this order: `actor_open` (persona `staff` = fresh account,
   signed in by the driver; `guest`), `actor_close`, `ui_state`,
   `ui_press`, `ui_fill`, `ui_navigate` (app paths only), `screenshot`,
   `console_errors`. Each call goes to `e2e/runs/<run>/journal.jsonl`;
   password values are written as `<redacted>`.

The driver refuses a base URL that is not loopback and an app without the
bridge (the bridge is the attestation of a test-env build until the
server-side `test-env` feature of AC-Q1 exists, **[U]**).

## Readiness

`actor_open` knows the page is ready from signals, never from a clock
(`awaitBridge` in `e2e/driver/bridge.ts`). It needs a 2xx answer for
`/login`, then the `load` event. The entry module installs the bridge
before the app starts, and module scripts run before `load`, so after
`load` the bridge is either there or never will be. A missing bridge is
reported with what the page showed (HTTP status, console errors, failed
requests); only a page that loaded cleanly is called "not a test-env build".
Before this, a fixed 5 s wait under two CI workers reported "not a test-env
build" for a page that had not loaded, and lost the cause.

Enforced by `e2e/tests/driver-readiness.spec.ts`: no fixed timeout,
sleep, timer or cause-dropping `catch` in `e2e/driver/` or `e2e/tests/`
(test budgets allowed); the real app has its bridge at `load`; and stub
apps for a slow script, a 500, a missing script and a build without the
bridge each give the right outcome.

# Decisions [D]

1. **Registry in the components, not a DOM scan.** Rejected: derive
   actions from the accessibility tree in the bridge. That is HTML
   analysis under another name, and it cannot know *why* a button is
   disabled (AIC-02).
2. **Registry is production code; the bridge is not.** The registry only
   holds what the page already renders, so it ships; it also gives every
   disabled button a tooltip with its reason (a user benefit). The window
   global exists only in the test-env build.
3. **Browser stays the host.** The web client is a React app; its state
   exists only in a running browser. Rejected: a server-side "view model"
   API that bypasses the client: it would test the server, not the web
   client, and miss client-only state (open menu, dialog, busy form).
4. **`press` clicks the element.** Rejected: call the handler directly.
   A click goes through the real event path, so an overlay, a hidden
   element or a broken handler shows up as a finding.
5. **The driver lives in `e2e/driver/`, not `tools/ai-driver`.** One
   Playwright pin, one lint and type check with the e2e tests, and the
   scenario runner (#191) reuses it. Supersedes the package path of
   [Driver tools](/ai-control/driver-tools.md).
6. **Raw controls are forbidden outside `resources/js/ui/`** by a unit
   test in the Frontend job (`raw-controls.test.ts`), with file and line.

# Red-team

* *A control escapes the registry* (a raw element, `role="button"` on a
  div): the raw-controls check fails. Not caught: a control rendered by a
  third-party component; none exist yet. **[U]** a check on new
  dependencies with interactive components.
* *Registry says enabled, DOM says disabled*: impossible by construction
  for `ActionButton`; the Playwright parity test of #189 checks it for
  every page anyway.
* *The bridge ships to production*: the Frontend job builds the release
  bundle and fails when it contains `__ulbUi`; only the E2E job builds
  with `VITE_TEST_ENV=1`.
* *Password echo*: `state()` returns `<set>` for a filled password field,
  never the value.
* *Messages and dialogs are read from the DOM* (`role=status`, `role=alert`,
  `dialog[open]`) inside the bridge: roles the page sets on purpose, not
  markup structure. **[U]** a registry for messages once toasts exist.
* *Reasons leak data* (a reason naming a person or V3 content): reasons
  are UI texts from `t()` or server messages the user sees anyway; the
  bridge returns them as `untrusted_app_content`.
* *Unstable IDs break scenarios*: IDs are literals in the code; a renamed
  ID fails the scenarios that use it (#191), which is the wanted signal.
