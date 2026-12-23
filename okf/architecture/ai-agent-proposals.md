---
type: Architecture
title: AI agent, proposal cards
description: Slice 5 of the agent in the chat (#826) - a writing tool call becomes a stored proposal that a person confirms or rejects; rules, commands, states, abuse potential.
tags: [architecture, ai-agent, chat, proposals]
status: draft
generated: { by: claude-code/sonnet-5.5, at: 2026-12-23T07:00:00Z }
sources:
  - id: ai-agent
    resource: /architecture/ai-agent.md
    title: "AI agent bundle: loop, settings, tools"
  - id: answering
    resource: /architecture/ai-agent-answering.md
    title: "AI agent: answering a mention, private conversation, audience"
---

# Proposal cards

This page belongs to [the agent bundle](/architecture/ai-agent.md) (slice 5,
CHT-09.4). The tools of [slice 3 and 4](/architecture/ai-agent-answering.md)
already turn every call of a writing command into a proposal that nothing
runs; this slice stores the proposal, shows it as a card and runs it after a
person confirms.

* **[D]** A proposal is a row of `ai_agent_proposals`: the asker, the
  command, the arguments as the model sent them, the space of the
  conversation (empty in the private conversation), the state (`pending`,
  `confirmed`, `failed`, `rejected`), who decided and when. Expiry is not
  stored: `rules::state_at` finds a pending proposal expired 24 hours after
  it was made (`PROPOSAL_TTL_SECS`).
* **[D]** The tool call stores it (`tools::call_in` returns the row's id
  with `Outcome::Proposal`) and the model hears "proposed, a person confirms
  it". The same rules as before hold: in a space only in the first round and
  only for a command of that space (#994). At most 20 pending proposals per
  asker; the 21st call is answered as an error and stores nothing.
* **[D]** The card shows the command's name and description, the arguments
  and the state (no person's name: only whether it is the viewer's own); it
  sits in a list "Vorschläge des Agenten" above the timeline of the space
  chat and above the input of the private conversation, not inside a message,
  and the list is not there while no card exists. The arguments are shown as
  the model sent them; the card is data and never markup.
* **[D]** Who sees a card: in the private conversation only the asker; in a
  space everyone who sees the space (`spaces::require_visible`), as the
  agent's answer there. Who may confirm: a person who sees the card and may
  run the command (`registry::may_run`, a bundle switched on, the command
  still on the admin's allow-list and not `never_for_agent`). Everyone else
  gets the card without the button. Whoever may confirm may reject; the asker
  may always reject.
* **[D]** Confirming claims the row once (`UPDATE ... WHERE state = 'pending'
  AND created_at` within the 24 hours, `RETURNING`), then runs the command
  through `registry::execute` **as the confirming person**: the command's own
  rights check, the write limit, the space switch and the input schema apply
  as for that person's own call. The agent account holds no right. A refusal
  or error of the command ends the proposal as `failed` with the status; it
  is never retried, the agent has to propose again. A refusal of the right
  before the claim (`403`) leaves the card pending for someone who may.
* **[D]** Commands: `ai_agent.proposals.show` (GET, the cards of the private
  conversation, or with `space_id` of that space), `ai_agent.proposals.confirm`
  and `ai_agent.proposals.reject` (POST, `{ id }`). All three take the person
  from the call; the card of a space is addressed by its object (the space is
  found from the row, an unknown or invisible card is `404`). The agent has
  none of them as a tool (`never_for_agent`): it cannot confirm its own
  proposal.
* **[D]** The event log gets `proposal.created`, `proposal.confirmed`,
  `proposal.failed` and `proposal.rejected` (CHT-09.7) with command and
  status, never the arguments' values.
* **[D]** The card list reloads after a press, every 10 seconds, and, in the
  private conversation, when a new message arrived. There is no event of its
  own: the agent's answer comes right after its proposals, and the 10 seconds
  cover the room.
* **[D]** A confirmation that the command refuses with `403`, `404` or
  `429` ran nothing and says nothing against the proposal: the card is
  given back (pending) and the log gets `proposal.refused`. Any other refusal
  or error ends it as `failed` (`422`, `5xx`).

# Abuse potential [V]

| # | Risk | Answer | Test |
|---|---|---|---|
| A20 | The agent confirms its own proposal, or a person confirms what they may not run | The three commands are no tools; confirming runs as the confirmer through `registry::execute`, a missing right is `403` and the card stays pending | Open, #826 |
| A21 | A proposal runs twice (double click, two people, two requests at once) | One claiming `UPDATE` decides; every other call gets `409` and nothing runs again | Open, #826 |
| A22 | An old proposal is confirmed after the situation changed | 24 hours, then no confirmation or rejection (`410`); expiry is read, never stored | Open, #826 |
| A23 | A person sees or confirms a card of a space they do not see, or of another person's private conversation | Space cards need `require_visible` (else `404`), private cards only their asker; the confirm command answers alike for "no such card" and "not yours" | Open, #826 |
| A24 | The model proposes a command of another space, an instance command or a command the admin removed, to be confirmed in a room | Unchanged from #994: in a space only commands of that space; confirming checks the allow-list again | Open, #826 |
| A25 | A flood of proposals fills the table or the card list | 20 pending per asker, further calls are errors; rows of decided or expired proposals are not listed after 7 days | Open, #826 |
| A26 | Arguments with personal data stay in the log or show to the wrong people | The log keeps command and status only; the card shows the arguments only to those who see the card | Open, #826 |
| A27 | A command's refusal text leaks to the room | Only the confirming person gets the refusal in the answer of the confirm command; the card shows the status number | Open, #826 |
