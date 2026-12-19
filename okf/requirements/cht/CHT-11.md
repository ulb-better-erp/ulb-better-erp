---
type: Requirement
title: "CHT-11 Chat als installierbare Desktop-App (PWA)"
description: "Requirement CHT-11 (chat) from a conversation of 2026-12-18: the chat alone as an installable PWA (spaces, threads, agent), not the whole ERP."
tags: [requirements, cht, chat, pwa, desktop]
generated: { by: claude-code/opus-5.5, at: 2026-12-18T09:45:00Z }
x-ulb-issue: 762
x-ulb-origin: conversation
x-ulb-system: chat
x-ulb-aspects: a6b74244d6cdfa50
sources:
  - id: owner
    resource: project thread "Add chat agent and desktop chat client", 2026-12-18 09:34 UTC
    title: "der chat muss als native desktop app installierbar sein ... der muss auch nur chat machen, nicht unbedingt das gesamte ERP system."
  - id: owner-pwa
    resource: project chat, 2026-12-18 09:34 UTC
    title: "ginge das mit chat vllt sogar via PAW app?"
  - id: owner-pwa-yes
    resource: project chat, 2026-12-18 09:35 UTC
    title: "die PWA App schon"
---

# CHT-11 Chat als installierbare Desktop-App (PWA)

The owner's text, word for word ([owner], [owner-pwa], [owner-pwa-yes]):

> der chat muss als native desktop app installierbar sein [...] der muss
> auch nur chat machen, nicht unbedingt das gesamte ERP system.
>
> ginge das mit chat vllt sogar via PAW app?
>
> die PWA App schon

("PAW" means PWA.) The open API for other native clients is CHT-10 and
is not built now.

## Criteria

- **CHT-11.1** The platform offers the chat as an installable web app
  (PWA: manifest, icons, own start address) that installs on Windows,
  macOS and Linux in Chromium-based browsers and opens in its own window
- **CHT-11.2** The app shows only the chat: the person's spaces with a
  chat, the space chat, threads, and the conversation with the agent
  (CHT-09) including its proposal cards; a link opens an artifact in the
  full platform in the browser
- **CHT-11.3** The app signs in like the platform (same session, OIDC)
  and has exactly the person's rights; signed out it shows only the
  sign-in
- **CHT-11.4** New messages arrive live; mentions and agent proposals
  raise a desktop notification while the app runs, if the person allowed
  it
- **CHT-11.5** The app meets the same design, keyboard and accessibility
  checks as the platform and has its own size budget

## Decisions

* **[D]** Same origin, own scope: the app lives under its own path
  (`/chat-app/`, manifest scope there) on the platform's origin, so it
  uses the session, CSRF and CSP that exist; no token API is needed.
* **[D]** The service worker caches only the app's code, never messages
  or other content (class V2 data on shared desktops); offline it says
  that it is offline.
* **[D]** Own entry point in the build with its own budget in
  `budgets.json`, so the chat app does not load the ERP's pages.
* **[U]** Push notifications while the app is closed (Web Push) need a
  push service the owner allows; not part of this requirement.
