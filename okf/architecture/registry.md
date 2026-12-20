---
type: Architecture
title: Registry, REST and MCP parity
description: How bundles register commands, views and switches; how REST and MCP call the same command with the caller's rights; the MCP endpoint (issue 13).
tags: [architecture, registry, mcp, rest, switches, core]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-09T12:10:00Z }
sources:
  - id: mcp-changelog
    resource: https://modelcontextprotocol.io/specification/2026-07-28/changelog.md
    title: MCP 2026-07-28, key changes (stateless, server/discover), read 2026-12-08
  - id: mcp-http
    resource: https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/streamable-http.md
    title: MCP Streamable HTTP 2026-07-28, read 2026-12-08
  - id: mcp-tools
    resource: https://modelcontextprotocol.io/specification/2026-07-28/server/tools.md
    title: MCP tools 2026-07-28, read 2026-12-08
---

# Requirements

| ID | Requirement | Where |
|---|---|---|
| S9 | Feature switches, routes, MCP tools, views registered by bundles | `src/registry/` |
| G7 | Every bundle outside the core has an on/off switch per instance and per space; off = actions refused, views hidden, data kept | `ulb_core::registry::is_on`, `src/registry/switches.rs` |
| GRD-14, INT-02 | MCP endpoint in the core, lists only tools of switched-on bundles | `POST /mcp`, `ulb_core::mcp` |
| INT-01 | Every command reachable through REST with the caller's rights | `src/registry/rest.rs` |

# Design [D]

Decided by Claude under the owner's delegation; overridable.

* **One command, two doors.** A `Command` (bundle, name, method, path,
  input schema, `run`) is the only implementation of an action. The
  registry mounts it as a REST route and lists it as an MCP tool with the
  same name; both doors call `registry::execute` with the signed-in user.
  Parity holds by construction, and the test
  `every_api_route_is_a_command_and_every_command_a_route` fails for any
  hand-written route under `/api/` (known exceptions are listed in the
  test with a reason). The flow nodes of `automation` will call `execute`
  too (integration-workflows, "one command layer").
* **Self-registration with `inventory::submit!`** in the file that defines
  the command, view group or bundle; no shared list names them
  ([pattern](/architecture/patterns/runtime-self-registration.md), issue
  125). `src/routes/web.rs` calls `registry::routes` once.
* **Input:** one JSON object. REST builds it from the path parameters plus
  the query (GET, DELETE) or the JSON body (POST, PUT, PATCH); a path
  parameter of digits becomes a number; a body field that contradicts the
  path is `422`. MCP passes `arguments` unchanged. Every path parameter
  must be a required property of the input schema (checked at start).
  The schema is the contract MCP clients read: a field the command needs
  must be `required` there (test `every_needed_field_is_declared_required`).
* **Input check [V]** (#882): the dispatcher checks every call against the
  input schema (`ulb_core::registry::input_errors`, `src/registry/gate.rs`),
  last before `run`: after read-only, write limit, switches, space hooks
  and the MCP clearance, as Laravel answers route binding and
  authorization before validation. Rights checks stay in `run`, so an
  unauthorised caller with invalid input gets `422`; the check is pure
  (schema plus input), so it tells nothing about data. A broken rule is
  `422` with German field errors ("Das Feld „x“ hat höchstens 200
  Zeichen."), dotted paths for nested fields, never the value; a present
  path parameter outside its rule is `404`, like a route whose constraint
  does not match. Null and blank text pass: REST trims strings and turns
  empty ones into null, and the command names an empty field in its own
  words, alike on both doors (follow-up #888: MCP does not trim yet). A
  non-negative whole number counts as its digits where a top-level field
  allows only text (REST turns digit path and query values into numbers).
  Enforced: `type`, `enum`, `const`, `pattern`, `minLength`, `maxLength`,
  `minimum`, `maximum`, `exclusiveMinimum`, `exclusiveMaximum`, `items`,
  `minItems`, `maxItems`, `uniqueItems`, `properties`, `required`,
  `additionalProperties`; annotations only: `title`, `description`,
  `default`, `examples`, `format`, `readOnly`, `writeOnly`, `deprecated`,
  `$comment`, `contentEncoding`, `contentMediaType`. The start check
  (`schema_problems`, `RegistryError::UnenforcedSchema`) refuses any other
  keyword, a pattern that does not compile, a keyword value of the wrong
  kind and `uniqueItems` without `maxItems` (the pairwise check must stay
  bounded). Tests: `crates/core/src/registry_input_tests.rs` (every keyword
  just inside and just outside its bound), `tests/input_schema.rs`
  `every_declared_constraint_is_enforced_alike_on_both_doors` (every
  command, every declared constraint, both doors).
* **Errors:** the command fails with the HTTP status REST answers (`403`,
  `404`, `422`). MCP returns it as a tool error (`isError: true`,
  `structuredContent: {status, message}`, plus `errors` with the field
  errors of a `422` exactly as REST answers them, #17); `5xx` becomes
  JSON-RPC `-32603` without the message, so server details do not leak.
  Every write command refuses alike on both doors, status and message
  (test `every_write_command_refuses_alike_on_both_doors`, generic over
  the registry; found with #17: MCP dropped the field errors).
* **Names:** `<area>.<action>`, a-z, 0-9, `_`, `.`, 3 to 64 characters,
  unique; also the MCP tool name (MCP allows `.`).
* **Switches:** table `bundle_switches` (bundle, space_id, enabled), space
  0 = instance. No row = on. Instance off wins over every space; a space
  can only switch off. The core (`core`) has no switch. Commands of a
  switched-off bundle answer `403` "bundle `x` is switched off" on both
  doors, also for a call of the unlisted MCP tool (same refusal as REST
  instead of "unknown tool"). Every bundle command declares how its space
  is found, next to the command: `inventory::submit!(CommandSpace {
  command, space })` with `SpaceOf::Path` (the path parameter
  `{space_id}`), `SpaceOf::Object(hook)` (the hook loads the addressed
  object and returns its space or `None`; it answers `404` for an unknown
  or invisible object, before the switch check, so the refusal reveals
  nothing) or `SpaceOf::Instance` (only the instance switch). The
  instance switch is read before the hook (#33, [V]): it says nothing
  about the object, so an off bundle refuses alike for every id
  (`an_off_bundle_refuses_before_its_object_hook_runs`). Core
  commands declare none [D] (#205). A command whose input has `space_id`
  must take it from the path (start check), so a caller cannot leave it
  out to pass a space switch; the command checks that its resource lies in
  that space (else `404`). **[V] A space switch refuses with `403` only a
  caller who sees the space;** for anyone else a space switched off
  answers `404` like an unknown space, so the switch does not reveal a
  hidden space (#276, test `a_hidden_space_answers_like_an_unknown_one`).
  Spaces: [spaces](/architecture/spaces.md); bundles call `spaces::require_visible`. `tools/list` reflects only instance
  switches (the endpoint is stateless and knows no current space).
* **Views:** a bundle registers its pages as `Views { bundle, prefix,
  routes, params }`; every route lives under its prefix and answers `404` while the
  bundle is off (instance, or the route's space), with the message
  "bundle `<key>` is switched off" so tests tell it from the bundle's own
  `404` (#33, `registry::switched_off_view`). **[V] Space of a view
  (#216):** the route's `{space_id}`; else every other route parameter is
  declared in `params` as `ViewParam { name, space }` with
  `SpaceOf::Object(hook)` (the same hook type as commands; the hook gets
  the signed-in caller and the route parameters, answers `404` for an
  unknown or invisible object) or `SpaceOf::Instance` (addresses nothing
  in a space). A route without parameters counts for the instance. A
  guest is sent to sign in before a hook runs. An undeclared parameter, or
  two object parameters without `{space_id}`, answers `500` (fail closed;
  `the_view_finds_one_object_or_fails_closed`); the generic test
  `every_view_parameter_of_a_bundle_declares_its_space` walks every view
  route of every bundle; the start check refuses `params` on core views,
  `space_id` or `SpaceOf::Path` as a declared parameter, and a name
  declared twice. The core's views have no switch and declare nothing. Prefixes must not
  overlap or touch `/api` and `/mcp`. Hiding navigation entries comes with
  the first bundle that has one.
* **[V] Write limit (#237):** `registry::execute` counts every command
  other than `GET` of an account against one limit, the same for REST and
  MCP (`src/registry/limit.rs`): `WRITE_LIMIT_PER_MINUTE`, default 60, a
  whole number from 1 to 10000, else the start stops. It is checked after
  the read-only refusal and before the space hook and `run`, so a refused
  call has no side effect; REST answers `429` with `Retry-After`, MCP the
  tool error with status `429`. The counter is the framework's rate
  limiter in the cache store (per account, a sliding minute). The load
  test (#184) writes about 20 a minute per user at its shortest think
  time.
* **Who switches:** the console (`bundle:switch <key> on|off [--space N]`,
  `bundle:list`) until the operator role of #9 exists; then a command
  `core.switches.update` follows. `core.registry.show` (`GET
  /api/registry`) lists bundles, switches and commands for every
  signed-in account.
* **Start check:** wrong keys, dependencies, names, paths, schemas or view
  prefixes stop the application at boot (`registry::check`). Every input
  property names its JSON type (`UntypedProperty`, #345); a bundle checks
  what others register with it through a `DeclarationCheck` (the inbound
  subscribers of mail-gateway), run in the same start check; test
  `tests/declarations.rs` registers one wrong declaration of each kind. Space
  declarations (`ulb_core::registry::check_spaces`, #205): every bundle
  command has exactly one, the core none; `Path` exactly when the path has
  `{space_id}`; `Instance` refused when the command takes an object id (a
  path parameter, or an input field `id` or `*_id`) [D]; `Object` needs
  such an id.

# MCP endpoint [D]

* Streamable HTTP, `POST /mcp`, one JSON object per answer, no SSE, no
  session. Speaks the stateless revision **2026-07-28** (`server/discover`,
  version and capabilities in `_meta`, `resultType`, `ttlMs`/`cacheScope`)
  [^mcp-changelog] and, for older clients, `initialize`/`ping` of
  2025-11-25, 2025-06-18 and 2025-03-26 without `Mcp-Session-Id`.
* Header checks of 2026-07-28: `MCP-Protocol-Version`, `Mcp-Method`,
  `Mcp-Name` (Base64 sentinel decoded) must match the body, else `400`
  `-32020`; unknown version `400` `-32022` with the supported list;
  unknown method `404` `-32601` [^mcp-http]. `GET`/`DELETE` answer `405`
  with `Allow: POST`, also without sign-in. An `Origin` header that does
  not name the request's host and port is `403` (scheme not compared: TLS
  ends at the proxy).
* `tools/list` is sorted by name, `cacheScope: private`, `ttlMs: 0`
  (switches can change any time) [^mcp-tools].
* Sign-in: the session of the web group (CSRF check passes for
  same-origin requests). API tokens for MCP clients without a browser
  come with #89; until then the AI driver uses a signed-in browser
  context.

# Red-team

| # | Risk | Answer |
|---|---|---|
| R1 | A bundle adds a REST route outside the registry, MCP cannot reach it | Parity test over the route table; exceptions need a line with a reason in the test |
| R2 | A command forgets its rights check | Rights stay in `run`, one place for both doors; tests per command (403/404) run over both doors (`rest_and_mcp_answer_alike`) |
| R3 | A switch blocks nothing (route added outside `Views` or `execute`) | `every_switch_blocks_every_command_and_view_of_its_bundle` runs over every registered bundle; views outside the prefix are not views of the bundle |
| R9 | A caller leaves out the space to pass a space switch | `space_id` only as path parameter (start check `SpaceOutsidePath`); generic test switches space 7 off for every bundle |
| R10 | The schema marks a field optional that the command needs; MCP clients leave it out and get `422` | `every_needed_field_is_declared_required` calls every command with exactly the required fields; a refusal for a missing or undeclared field fails |
| R11 | An input relies on request-level `authorize`, which `Call::valid` cannot run without an HTTP request | Rights checks only in `run`; `no_input_relies_on_request_authorization` scans `src/` |
| R12 | A tool result breaks MCP clients: `structuredContent` must be an object | Only object values go into `structuredContent`, lists and empty results stay in the text block; the shared test helper asserts it for every call |
| R13 | A command addresses an object by its own id (`/api/tickets/{ticket}`) and passes the switch of the object's space (security audit 2026-12-09, #205) | Every bundle command declares `Path`, `Object(hook)` or `Instance`; start check refuses a missing declaration and `Instance` with an object id; `execute` asks the hook; test `a_space_switch_blocks_commands_on_objects_of_that_space` (REST + MCP) |
| R14 | The same gap for views: a view route with an object parameter but no `{space_id}` is checked only against the instance switch (#216) | Every view parameter declares `Object(hook)` or `Instance`; the middleware asks the hook and fails closed on an undeclared one; tests `a_space_switch_blocks_views_of_objects_of_that_space`, `every_view_parameter_of_a_bundle_declares_its_space`, `the_view_finds_one_object_or_fails_closed` |
| R15 | A schema constraint (`pattern`, `maxLength`, `enum`, `minimum` ...) is documentation only and the command accepts what the schema forbids (#882: a key `Bad Name!` against `^[a-z][a-z0-9_]{0,63}$`) | Input check in the dispatcher for every command; start check refuses keywords it does not enforce; `every_declared_constraint_is_enforced_alike_on_both_doors` sends a value just outside every declared constraint on both doors |
| R16 | The input check itself costs quadratic time (`uniqueItems` on an unbounded list, before the rights check) | Start check needs `maxItems` beside `uniqueItems`; a list over `maxItems` is not compared pairwise (`a_list_over_its_maximum_count_is_not_compared_pairwise`) |
| R4 | Tool list leaks commands of switched-off bundles | Not listed; calling them returns the switch refusal |
| R5 | Server errors leak internals through MCP | `5xx` maps to `-32603` without message (test) |
| R6 | DNS rebinding against the endpoint | Origin check; session cookie needed |
| R7 | One switch query per command call under 2,000 users | One indexed query (`unique(bundle, space_id)`); cache when the load test shows a need |
| R8 | Inventory registration depends on linking: a bundle crate that nothing references registers nothing | Bundle glue is a module of the application crate (`crate::bundles::<key>`, [repository layout](/ops/bundles.md)), so it is always linked; the start check and `bundle:list` show what registered; with the first bundle (#18) a test fails when a crate under `crates/bundles/` has no registered `BundleEntry` |

[^mcp-changelog]: MCP 2026-07-28 changelog.
[^mcp-http]: MCP Streamable HTTP 2026-07-28.
[^mcp-tools]: MCP tools 2026-07-28.
