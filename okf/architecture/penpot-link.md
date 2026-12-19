---
type: Architecture
title: Bundle penpot-link
description: Penpot links of requirements (#78, slice #79; ANF-10) - what a link stores, which URLs count as designs, rights and abuse potential.
tags: [architecture, bundle, penpot-link, requirements]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-16T15:30:00Z }
sources:
  - id: issue-79
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/79
    title: "penpot-link: Link requirements to Penpot designs"
---

# Bundle penpot-link

Links from a requirement to designs in the department's Penpot (ANF-10).
The design and its decisions are on [requirements](/architecture/requirements.md)
("Built in #79"); the rules are in the crate `ulb-bundle-penpot-link`, the
glue in `src/bundles/penpot_link/`.[^issue-79]

* A link stores the design's URL, its Penpot file ID, a title and
  optionally a preview image (an image file of the requirement's space).
  Penpot is never called and nothing of it is copied.
* `PENPOT_URL` (`https://host`, default `https://design.penpot.app`)
  names the instance; links to any other host are refused.
* Read: whoever reads the requirement (a submitter sees no preview).
  Write: `requirements.write` on the space's team.

# Abuse potential [D]

| # | Risk | Answer | Test |
|---|---|---|---|
| P1 | A link leads to another site, or its preview shows a file of another space | Only `https://` links to the `PENPOT_URL` host with a UUID `file-id`; previews only images of the requirement's space; writers only | `a_requirement_links_penpot_designs_with_title_and_preview_req_anf_10_1_e246`, `a_submitter_reads_the_links_without_the_space_s_files_req_anf_10_1_e246` |
| P2 | One door offers what the other refuses | Every command runs through REST and MCP in one test | `every_penpot_command_answers_alike_through_rest_and_mcp` |

[^issue-79]: Issue #79, slice decision ANF-10.
