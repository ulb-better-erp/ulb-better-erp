---
type: Design
title: ClassProposal
description: Notice under an artefact's meta line with what the personal data check proposes (CLS-02.8) and the decision on it.
tags: [ui, components, references, classes]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-20T15:10:00Z }
---

# `ClassProposal` (`resources/js/references/ClassProposal.tsx`)

What the personal data check proposes for one artefact (requirement,
ticket, wiki page): an amber notice "Vorschlag V3: Der Text enthält
personenbezogene Daten (E-Mail-Adresse, Name)." It names the kinds found,
never a value. Without a proposal it renders nothing. It sits under the
page's meta line with the [ClassBadge](class-badge.md), never inside the
heading.

| State | Look | Check |
|---|---|---|
| no proposal | nothing | `ClassProposal.test.tsx` |
| proposal, class admitted here | notice, "Als V3 einstufen" and "Vorschlag verwerfen" | `ClassProposal.test.tsx` |
| proposal, class not admitted (zone N, a wiki page in GitLab) | notice asking to remove the data, only "Vorschlag verwerfen" | `ClassProposal.test.tsx` |
| reader who may not decide | notice without buttons | `ClassProposal.test.tsx` |
| refused decision | the server's message as an `Alert` | - |

Accepting sets the class (`references.class.update`), dismissing calls
`references.class.proposal.dismiss` with the kinds the notice showed
(a proposal that changed since answers 409 and the message shows); both
reload the page. A ticket's
requester never sees the notice: the check also reads the team's internal
notes, so the server leaves the proposal out of the requester's view.
