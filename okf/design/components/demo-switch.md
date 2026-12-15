---
type: Design
title: DemoSwitch
description: "Shell part of demo instances: quick switch between the demo accounts, in the navigation and on the login page."
tags: [ui, components, demo, shell]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-11T00:30:00Z }
---

# `DemoSwitch` (`resources/js/shell/DemoSwitch.tsx`)

Demo instances only: "Demo: Ansicht als" in the navigation, a bordered box
that opens the list of accounts (`DemoAccountList`, also on the login page
under "Demo-Konten"); one click signs in as that account (`POST
/demo/switch`). Renders nothing without the page prop `demoAccounts`, which
the server sends only with local accounts in APP_ENV local, testing or demo
([preview](/ops/preview.md)).

| State | Look | Check |
|---|---|---|
| closed | toggle button, `aria-expanded=false` | E2E demo switch |
| open | bordered box with one link per account | E2E demo switch, axe |
| no prop | nothing rendered | `props.test.ts` |
