---
type: Architecture
title: Chat
description: Bundle chat (issue 29, slice 30) - a chat per space, a thread per artifact shown as a block in the space chat, live delivery over the space's private channel, rights, switch and abuse potential.
tags: [architecture, bundle, chat, realtime, spaces]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-10T06:30:00Z }
sources:
  - id: issue-30
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/30
    title: "chat: Space chat and threads per artifact"
  - id: broadcasting
    resource: https://github.com/laravel/rust-framework/blob/eb0a7ab/docs/broadcasting.md
    title: Laravel for Rust - broadcasting (read 2026-12-10)
---

# Requirements

| ID | Requirement | Where |
|---|---|---|
| CHT-01 | Chat per space; thread per artifact; threads appear in the space chat as expandable blocks; messages arrive within 1 s for 2,000 concurrent users | this page |
| CHT-02 | Chat column right, always visible, collapsible; nothing covers it | [shell](/architecture/shell.md), `resources/js/shell/chat.ts` (built before this bundle) |
| CHT-03 | Everyone concerned notices ("jeder kriegt es mit"); G5 [V] in-app plus mail | live delivery below, mentions in-app and by mail ("Mentions") |
| CHT-04 | With an open work item or ticket its reference stands in the input (switchable); quick switch between space and threads; a new chat on the shown artifact | #31, "Browser input" below |
| CHT-05 | `/` actions, `#` references, `@` mentions with notification | #31, "Mentions" below |

# Model [V]

* Layout as decided in [bundles](/ops/bundles.md) "First bundle": rules in
  `crates/bundles/chat` (`ulb_bundle_chat::rules`), glue in
  `src/bundles/chat/`, table `chat_messages` (space, author, `thread`,
  body). Class V2 like the space rows: zone N holds V1 and V2 spaces, a V3
  space's messages exist only in zone V3.
* A thread is keyed by an artifact ID (`WI-405`, `ORG-3`): one thread per
  artifact and space, no own table. Writing in a thread needs an artifact
  the writer sees (references resolver, else `404` like every hidden ID);
  reading it needs only the space, since its block and the broadcast reach
  every reader of the space anyway (found in review: a reader without the
  artifact saw the block but could not open it).
* The space timeline holds messages outside threads and each thread as one
  block (artifact, count, latest message) at the place of its latest
  message, newest last; `before` (a message id) pages back, also in a
  thread, and the column offers "Ältere Nachrichten laden". Two indexed
  queries load at most `limit + 1` of each; `rules::page` cuts the page (test
  `a_page_of_partial_loads_equals_the_timeline_over_all_messages`).
* A message is plain text, trimmed, 1 to 4,000 characters; IDs in it become
  badges in the browser (references).
* Commands (REST and MCP, space from the path, so the space switch counts):
  `chat.timeline`, `chat.threads.show`, `chat.messages.store`.
* Page `/chat/spaces/{space_id}` fills the slot "Chat" of the space page
  and names the space in the prop `chat`; the chat column shows the chat
  of the page's space (prop `chat` or `space`), else the space shown last.
  A page of an artifact names `chat: { space_id, thread }` to show its
  thread (comes with the first bundle that has artifact pages).

# Rights [V]

* Everyone who sees the space (`spaces::require_visible`, organisation
  rule) reads and writes its chat; read-only accounts only read (registry).
  No own permission key: the chat is the team's conversation, CHT-03
  "jeder kriegt es mit". An owner can narrow this later with a key.
* RCH-02 [V]: authors are named only to whoever sees the persons of the
  space's team (its members, units it was released to, holders of
  `org.people.view`; `org::sees_persons_in`), and everyone sees their own
  name. A unit above that sees the space reads the messages without
  authors. The live channel names authors, so only those readers may
  subscribe; the others reload every 60 s (found in review via
  `every_read_command_is_classified_for_persons`).
* Hidden or unknown space: `404` on both doors and the page; switch off for
  the instance or the space: commands `403`, page `404`, slot hidden,
  channel refused; the column says the chat is switched off and stops
  reloading.
* A hidden space answers `404` also when the chat is switched off there:
  the registry checks visibility before it names the switch (#276).

# Live delivery [V]

* The framework's broadcasting: each new message is published immediately
  (not through the queue, so no worker delay) on the private channel
  `spaces.{id}.chat` as `chat.message`, payload the message as the
  timeline shows it. A failed publish is logged; the message stays stored.
* The channel check (`src/routes/channels.rs`) asks the same rule as
  reading: sees the space and the bundle is on for it.
* Browser: Echo over the Pusher protocol (`resources/js/shell/live.ts`)
  to the page's own origin, where the proxy hands `/app/...` to the live
  server, when the shared prop `live` carries the server's public key (set
  at run time, #277); without it (local, CI, `BROADCAST_CONNECTION=log`)
  the chat reloads every 15 s.
* **[E]** Production live server (Q14, owner 2026-12-10): a self-hosted
  Pusher-compatible server that scales over Redis, so several app and
  socket instances share the channels (HA). The application and the
  browser speak the Pusher protocol and need no change for it; the
  framework's `reverb:start` (one process, no HA) stays for local work.
  Built in #277: Sockudo with Redis in `compose.yaml`
  ([image and Compose](/ops/docker.md)).
  The 1 s budget for 2,000 users is measured once it runs; the load test
  (`crates/bundles/chat/load.json`) covers the HTTP side (reading the
  timeline, writing).

# Mentions [V] (#31, CHT-05)

* A message names persons as `@Name` in its text and lists their account
  ids in `mentions` (the browser fills both from `chat.members`). The
  server checks each id (`rules::check_mentions`): a member of the space's
  team (so the person reads the chat) whom the writer sees (RCH-02,
  `org::persons_seen_by`), and `@Name` in the text, so every reader sees
  whom the message notifies. At most 10 per message; the writer and
  duplicates are dropped; anything else answers `422` and stores nothing.
* Each mentioned person gets one row in `chat_mentions` (class V2 like the
  message): their in-app notification. `chat.mentions.index` lists the
  caller's newest 50, only from spaces they still see and where the chat
  is on, authors hidden as in the chat; `chat.mentions.read` marks one
  read (`404` for anyone else's).
* `chat.members` offers the mentionable persons of a space: empty for a
  reader who does not see the team's persons, so they mention nobody.
* Mail (G5 "in-app plus mail", #29): each mention also records one mail
  through mail-gateway (outbox key `chat-mention-<id>`, so never twice),
  only while that bundle is on and has SMTP (optional integration). The
  mail names the space and links its chat, never the message, its author
  or other persons (`rules::mention_mail`), so it is harmless when
  forwarded.

# Browser input [V] (#31, CHT-04)

* An artifact page (`/r/{id}`) carries `chat = {space_id, thread}` when
  the artifact belongs to a space; the chat panel then opens that thread
  and offers a switch "Raum-Chat" / "Thread <id>".
* With the switch "Bezug vorbelegen" (on by default, kept in local
  storage) the input starts with `#<id>`.
* `/raum`, `/thread [ID]`, `/hilfe` are handled in the browser
  (`shell/chatInput.ts`); an unknown `/` command shows a hint and sends
  nothing. `#` suggests references, `@` suggests `chat.members`; the ids
  of the chosen persons go into `mentions`.
* The panel polls `chat.mentions.index` every 60 s and shows unread
  mentions with "Als gelesen markieren".
* Every template UI id keeps the bridge naming rule
  (`resources/js/ui/ui-ids.test.ts`).

# Abuse potential [V]

| # | Risk | Answer | Test |
|---|---|---|---|
| C1 | Reading or writing the chat of a space one may not see | `require_visible` first, `404` like an unknown space | `who_cannot_see_the_space_neither_reads_nor_writes` |
| C2 | Listening on another space's channel | channel check asks the same rule | `who_cannot_see_the_space_neither_reads_nor_writes` |
| C3 | Thread on a hidden artifact reveals or probes it | resolver must answer for the writer; unknown and hidden alike `404`; reading answers only from the space's own messages | `a_thread_needs_an_artifact_the_writer_sees` |
| C4 | REST and MCP differ | one command each, both doors tested | `rest_and_mcp_answer_alike` |
| C5 | Switch bypassed | registry switch per instance and space, page and channel too | `the_switch_of_the_space_blocks_the_chat`, `every_switch_blocks_every_command_and_view_of_its_bundle` |
| C6 | Flooding a space (mass messages) | write limit per account on every write command (#237), 4,000 characters per message | `empty_and_too_long_messages_are_refused` |
| C7 | Broadcast carries more than readers may see | payload is the message only; only readers who may see its author subscribe | `a_new_message_is_published_on_the_space_channel` |
| C8 | The division learns who works in a team (RCH-02) | authors hidden without sight of the team's persons, channel only with it | `authors_are_named_only_to_who_sees_the_team`, `authors_are_hidden_from_who_does_not_see_the_team` |
| C9 | Notifying people outside the team, or many at once (spam) | only team members the writer sees, named in the text, at most 10 per message, plus the write limit | `mentions_outside_the_team_or_the_text_are_refused`, `at_most_ten_persons_per_message` |
| C10 | Learning who is in a team through `@` (RCH-02) | `chat.members` is empty without sight of the team's persons; refusals do not tell hidden from unknown | `only_who_sees_the_team_mentions_and_is_offered_persons` |
| C11 | Reading or marking someone else's mentions | only the caller's own; `404` otherwise; gone when the space is hidden or the chat off | `a_mention_notifies_the_person_until_read`, `mentions_vanish_with_the_space_or_the_switch` |
| C12 | A mention mail leaks the conversation or the team when forwarded | the mail names only the space and links the chat; reading still needs a sign-in; no mail while the gateway is off or without SMTP | `a_mention_mails_the_person_without_the_message`, `no_mention_mail_while_the_mail_gateway_is_off`, crate `a_mention_mail_names_the_space_and_links_the_chat_only` |
| C13 | Markup in a message runs in other readers' browsers | messages are text; no component renders HTML (`dangerouslySetInnerHTML` is refused everywhere in the client) | `resources/js/shell/changelog.test.ts` |

* A thread's artifact ID is visible as text to every reader of the space,
  also to one who may not see the artifact; the badge resolves only for
  those who may. Who writes about a hidden artifact in a broader space
  chooses that, as in any text.
* V3 content in a V2 space is a user's error the chat cannot detect; the
  V4 flag (#116) applies to artifacts, not to chat text yet. One
  exception: for a language model the chat's reads leave out the thread
  of a flagged artifact (`chat::kept_from_model`, #1073); people read a
  thread with its space as before.
