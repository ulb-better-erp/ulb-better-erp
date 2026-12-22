---
type: log-entry
date: 2026-12-16T21:30
kind: Feature
issues: [415, 373, 369]
---

LLM providers of bi-platform: the admin (`bi_platform.llm.manage` on the
root) configures several OpenAI-compatible providers with models, a
default model, the path of the key file and token budgets
(`bi_platform.llm.providers.index/save/test`). The wire format and the
rules are framework-free in `ulb_bundle_bi_platform::llm` instead of the
planned core trait (the core's list is a shared file); the call uses the
framework's HTTP client, so tests replay recorded answers. The key is
read per call, never returned or stored, failures carry no provider body,
an echoed key is redacted. Budgets refuse before sending (429). Each
provider is the connection `llm-<name>` (no `:` in a kind), V1 at the
start, listed and cleared through the new extension point
`connections::KindSource` ([BI platform](/architecture/bi-platform.md),
[data access](/architecture/data-access.md)).
