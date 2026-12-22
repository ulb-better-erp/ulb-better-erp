---
type: log-entry
date: 2026-12-16T23:45
kind: Feature
issues: [414, 373]
---

Pages of bi-platform: `/bi` lists the dashboards a person sees, a
dashboard page draws each tile from its query through the same gate as
`bi_platform.query` (filters of the spec as query parameters; a failing tile
says why, the others draw), and `/bi/builder` builds a dashboard without any
LLM: model, measure, grouping, time grain and kind, the same spec and
validator as the chat, with the spec editable as text. Charts are drawn as
SVG from the chart block (component `Chart`) instead of the Vega runtime [V]:
Vega would add about 850 KB to the image, nothing is evaluated, the CSS
budget holds ([BI platform](/architecture/bi-platform.md)).
