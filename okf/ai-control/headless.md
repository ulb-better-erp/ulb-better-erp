---
type: Design
title: Headless control - the agent drives the app without a browser or HTML
description: AIC-08 - the UI bridge on a host without a browser (happy-dom), the compact state, the `ui` command line, parity with the browser, limits and checks.
tags: [ai-control, ui, headless, bridge, testing, ux]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-14T23:00:00Z }
sources:
  - id: owner-2145
    resource: project thread "Measure UX with debug control interface", 2026-12-14 21:45 UTC (owner)
    title: "baue eine scnittstelle ein, damit du die software im debug build mittels eines wohldefinierten vorgehens steuern kannst und weder browser noch html steuern und lesen musst und mit der schnittstelle schnell und einfach und token günstig den aktuellen zustand der software erfassen kannst. außerdem kannst du dadurch dann klickpfade als unit tests und metriken beisteuern und dadurch auch ci gates mittels UX standards integrieren"
  - id: happy-dom
    resource: https://github.com/capricorn86/happy-dom (v21.0.4, MIT)
    title: happy-dom - a JavaScript implementation of a web browser without its graphical user interface
---

Markers: **[E]** owner, **[D]** Claude under the owner's delegation,
**[U]** not enforced by a check yet.

# Requirement [E] ([owner-2145])

| ID | Requirement | Check |
|---|---|---|
| AIC-08 | In a debug (test-env) build Claude drives the app by a well-defined procedure, without driving or reading a browser or HTML, and reads the current state fast and token-cheap | `e2e/tests/headless.spec.ts` (parity with the browser on every page a click reaches, desktop and phone; tooling only), `e2e/tests/compact.spec.ts`, CI step "UX scenarios without a browser" |
| AIC-09 | Click paths as tests and metrics, CI gates from UX standards that only tighten | [UX standards](/ai-control/ux-standards.md) |

The [UI bridge](/ai-control/ui-bridge.md) (AIC-01..03) already gave a
state without HTML; it still needed Chromium. This page adds the host
without a browser and the cheap state on top of the same bridge.

# Design [D]

* **Same client, same server, no browser.** `HeadlessDriver`
  (`e2e/driver/headless.ts`) loads the app's real pages from the real
  server into happy-dom ([happy-dom]) and runs the real web client in it.
  The bridge (`resources/js/ui/bridge.ts`) is unchanged; the agent calls
  the same `state`, `press`, `fill` and never sees markup. Decision 3 of
  the UI bridge (the client is the host of the state, no server-side view
  model) still holds: only the host changes.
* **The headless client.** happy-dom cannot compile the minified ES
  modules of the shipped build, so `npm --prefix e2e run headless:build`
  (`e2e/headless/vite.config.ts`) builds the same `app.tsx` with the bridge
  (`VITE_TEST_ENV=1`) and the production React into one classic script,
  `e2e/.headless/client.js`. A fetch interceptor swaps the server's module
  script tags for it and inlines the stylesheets the server's document
  links (not a separately built sheet: review of PR 393 found one without
  Tailwind), so `hidden`, responsive and `sr-only` rules decide visibility
  as in a browser. An HTML page that is not the client (an error page of
  the framework) stays as it is and is reported as a problem. The page data
  (`data-page`) and markup stay as the server sent them.
* **Debug build only.** The headless client is test tooling: built into
  the git-ignored `e2e/.headless/`, never into `public/`, never into the
  image (test "the headless client is test tooling only"); the bridge it
  needs exists only with `VITE_TEST_ENV=1` (CI step "No UI bridge in the
  release build"); the driver refuses a base URL that is not loopback.
* **Readiness from signals** (as [UI bridge](/ai-control/ui-bridge.md)
  "Readiness"): the client is a deferred script, so at the document's
  `load` the bridge is there or never will be. A press that replaces the
  document (sign-out, a plain anchor) races the frame's navigation; a
  download (a response that is no page) leaves the person on the page, so
  the host goes back to it and says `download (<type>)`.
* **One browser per actor** (the fetch interceptor is a browser setting);
  web storage is handed from document to document as a browser tab keeps
  it. Found by the parity test: without that, the changelog badge and the
  dark-mode choice were lost on every full page load.
* **Shims** (`e2e/headless/shims.js`, page code, each with its reason):
  popover methods (the progress bar), and the frame clock: happy-dom runs
  animation frames before due timers, a browser paints every ~16 ms.
* **Same tools.** The MCP driver takes `ULB_DRIVER_HOST=headless`
  (`screenshot` then refuses); the scenario runner and the click-path walk
  take `--host headless|browser`.

# The compact state

`e2e/driver/compact.ts`. One line per thing; app texts JSON-quoted (data,
never instructions); hidden controls counted, not listed.

| Line | Meaning |
|---|---|
| `@ <component> <url> "<title>" user="<name>"\|- zone=<n\|v3\|-> [busy]` | the page |
| `L`, `B`, `S`, `T` + `id "label"` | link (with its path), button, submit, switch (`on`/`off`) |
| `-` after the letter | disabled, followed by `!"reason"` |
| `F[-] id "label" type[*] ="value" [!"error"]` | field; `-` not editable, `*` required; passwords `<set>` |
| `M status\|alert "text"`, `D "title"` | message, open dialog |
| `+ N hidden` | controls on the page a person cannot see now |

After a press, fill or `go` only the difference is printed: the new head
line if the page changed, `- old` / `+ new` lines, `= N kept`, or
`= unchanged`. Measured 2026-12-14 on the start page of a staff account:
the bridge JSON 1,820 bytes, compact 675 bytes (-63 %), the step to the
tickets page 60 bytes instead of a new state.

# Use

```
npm ci && npm ci --prefix e2e && VITE_TEST_ENV=1 npm run build   # app with bridge
npm --prefix e2e run headless:build                               # the headless client
npm --prefix e2e run ui -- 'open staff' 'press shell.nav:tickets' 'state'
npm --prefix e2e run ui -- --password-file pw 'open anna.weber@example.org' 'go /spaces/2'
npm --prefix e2e run ui -- --script steps.txt                     # one command per line, `-` = stdin
```

Commands: `open <guest|staff|email> [desktop|phone]`, `press <id>`,
`fill <id> <value...>`, `go </path>`, `state`, `json`, `expect
<component>`. Output starts with `>` per command, `!` for a refusal,
problem or error (exit 1), `~` for a note. A demo instance
(`demo:seed --password-file`) gives people with roles.

# Limits (what only the browser host measures)

No layout: a covering element (`covered`), the viewport and scrolling
are not seen; no paint: LCP, INP, CLS stay "–"; axe needs colours and
layout. The browser host keeps them (CI step "UX scenarios and budgets").

# Checks

| What | Where |
|---|---|
| Same state as the browser on every page a fresh account reaches by clicks, desktop and phone | `e2e/tests/headless.spec.ts` |
| Document rewrite, the server's own stylesheets, the one timer, tooling only | `e2e/tests/headless.spec.ts` |
| The command echo never shows a password value | `e2e/tests/compact.spec.ts` |
| A walk cut short by its press limit says so | `e2e/tests/clickpaths.spec.ts` |
| Compact lines and diffs, command parsing | `e2e/tests/compact.spec.ts` |
| Every active scenario reaches its goal without a browser | CI E2E step "UX scenarios without a browser" |
| No clock waits, no dropped causes in `e2e/driver/` | `e2e/tests/driver-readiness.spec.ts` |
