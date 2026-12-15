---
type: Architecture
title: Identity - sign-in, accounts and sessions
description: How people sign in (OIDC, local accounts for test and demo), the account kinds staff, stakeholder and requester, sessions, throttling, and the red-team of the design.
tags: [architecture, security, identity, sign-in, sessions, core]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-08T18:45:00Z }
sources:
  - id: issue-8
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/8
    title: "Issue #8, core: Sign-in, accounts and sessions"
  - id: laravel-auth
    resource: https://github.com/laravel/rust-framework/tree/eb0a7ab/docs
    title: Laravel for Rust 0.2.0 - authentication.md, social-login.md, session.md, csrf.md, rate-limiting.md
---

# Requirements

| ID | Requirement | Marker |
|---|---|---|
| GRD-15, RCH-03 | Stakeholders work only through the platform and get no rights in GitLab groups; the platform acts for them | [E] (C6 in [Conflicts](/requirements/conflicts.md)) |
| TKT-11 | Requests without sign-in, by mail; the account model allows requesters | [E] |
| C6 | OIDC as the one sign-in port; local accounts for the test environment and the demo | [V] |

# Design

Code: `src/identity/` in the application crate, because only the
application can register an authentication guard
([bundles](/ops/bundles.md)). The account rules (`account.rs`: kinds,
`may_sign_in`, `normalize_email`) are framework-free and move into
`ulb-core` when the first bundle needs them (gitlab-sync, #18) [D]; until
then no shared `crates/core/src/lib.rs` line is edited (merge-conflict
check, #118).

* **Framework first [D]:** Laravel's session guard, `Auth::validate` and
  `Auth::login` (new session ID on sign-in), `logout` (new session ID and
  CSRF token), `PreventRequestForgery`, `rate_limit`, and social login for
  OIDC (state, PKCE, code exchange). Nothing of this is rebuilt.
* **Account kinds [D]** (`users.kind`): `staff`, `stakeholder`,
  `requester`, `technical`. Only `staff` may hold GitLab rights
  (`AccountKind::may_hold_gitlab_rights`). Enforcing it, the technical
  GitLab account and the audit naming the person (C6) belong to gitlab-sync
  (#18), which must call this function;
  requesters never sign in; an unknown stored value reads as `requester`.
  `technical` (#159, [zones](/architecture/zones.md)): a machine account,
  never signs in, reaches the API with a token only and runs `GET`
  commands only (`AccountKind::read_only`); never matched by email.
  Roles and organisation units come from their own slices; the kind is not
  a role.
* **OIDC [D]:** one provider named `oidc`; `OIDC_AUTHORIZE_URL`,
  `OIDC_TOKEN_URL`, `OIDC_USERINFO_URL` (all or none, `https://` except
  localhost; an invalid setting stops the start), `OIDC_CLIENT_ID`,
  `OIDC_CLIENT_SECRET`. `OIDC_CLIENT_SECRET_FILE` works once the
  `NAME_FILE` allow-list of the Docker work (#113, #110) contains it [U]. Profile from the user
  info endpoint. Without the settings the routes answer `404`.
* **First sign-in [D]:** creates a `stakeholder` without password, only with
  a verified address. A returning user is found by provider and subject,
  never by address. Staff is granted by an administrator (later: roles).
  This deviates from C6 ("the GitLab instance is the OIDC provider for
  teams, local accounts for stakeholders"): the provider cannot tell staff
  from stakeholders, so the fewest rights come first [D].
* **Requesters (TKT-11, "requesters with Uni login or mail") [D]:** a
  requester created from a mail (no password, no provider) who later signs
  in with the organisation's login is taken over by the provider's verified
  address and becomes a `stakeholder`. This is the only match by address;
  the provider is the organisation's own (C6), whose administrators are
  trusted (social-login.md warning).
* **Local accounts [D]:** password sign-in only with
  `AUTH_LOCAL_ACCOUNTS=true` (default off; on in `.env.example`), and only
  with `APP_ENV` `local`, `testing` or `demo`; otherwise the start fails. Created by `user:create <email> <name> --kind staff|stakeholder
  --password-file PATH` (or a prompt); at least 12 characters.
* **Sessions [D]:** the framework's database sessions; no "remember me"
  (a 400-day cookie would bypass the once-per-session second factor of the
  V3 zone, #16); Inertia history encryption, cleared on sign-out.
* **Shared prop:** `auth.user` = `{id, name, email, kind}` or `null`, built
  field by field, never the model.

# Red-team [D]

| # | Attack | Answer | Test |
|---|---|---|---|
| I1 | Session fixation: a session ID planted before sign-in | Sign-in regenerates the ID; the planted session stays a guest | `a_session_known_before_sign_in_is_not_signed_in` |
| I2 | CSRF on sign-in or sign-out | `PreventRequestForgery` in the web group (Sec-Fetch-Site or token); sign-out is POST only | framework; e2e posts with the XSRF token |
| I3 | Password guessing | Failures count against address+IP 5/min, IP 50/min, address 20/h; success clears only address+IP | `five_failures_a_minute_...`, `a_success_clears_only_...` |
| I4 | Account takeover through the IdP by address (IdP admin sets a victim's address) | Never link by address; a taken address is refused. Exception: requesters known only by mail (no password, no provider), who hold no more than their own requests | `an_existing_account_is_never_linked_by_address`, `a_requester_with_a_password_is_not_matched_by_address` |
| I5 | Account enumeration | One message for unknown address, wrong password, disabled and requester accounts | `refused_accounts_get_the_same_answer_...` |
| I6 | Forged callback, replayed state | Social login checks state against the session (`403`) | `a_callback_without_a_started_login_is_refused` |
| I7 | A disabled account keeps its session | Middleware signs it out on the next request and clears the Inertia history | `an_account_disabled_while_signed_in_is_signed_out` |
| I8 | Secrets in env, logs or props | Client secret via the `NAME_FILE` allow-list (#113, [U] until it lists it); the e2e password is a fixture of the CI test database only; `Password` type keeps passwords out of logs; password, token and kind fields are `serde(skip)` | `pages_share_only_the_safe_fields_...` |
| I9 | Plain-HTTP or half-configured IdP | Start fails; only a demo (`APP_ENV` demo, local, testing) may reach its provider as a Compose service over `http://` ([Keycloak demo](/ops/keycloak-demo.md)) | `a_plain_http_provider_stops_the_start`, `production_never_reaches_a_provider_over_plain_http` |
| I10 | Local accounts left on in production | Default off; `AUTH_LOCAL_ACCOUNTS=true` stops the start unless `APP_ENV` is `local`, `testing` or `demo` [D] | `local_accounts_in_production_stop_the_start` |
| I11 | Lock-out of a person by failing on their address (address limit 20/h) | Accepted for local accounts (test and demo only); OIDC users are not affected | - |
| I12 | Client IP behind a reverse proxy is the proxy's | `TRUSTED_PROXIES` names exactly the proxy (single addresses, #160); Compose sets it to the proxy's fixed address | `tests/proxies.rs` |
| I13 | Two parallel first sign-ins of one subject | Unique `(provider, provider_id)` and `email`; the second fails with an error, no duplicate | - |

# Production checks and security headers (#267)

* **[V]** `APP_DEBUG=true` stops the start unless `APP_ENV` is `local`
  or `testing` (#267): the framework's debug page shows backtraces and
  source paths. Rule: `src/config/production.rs`; boot test
  `debug_in_production_stops_the_start` in `tests/security_headers.rs`.
  Same pattern as the Secure cookie check of #204 ([Docker](/ops/docker.md)).
* **[V]** Every response carries security headers (#267): the framework's
  `X-Frame-Options: SAMEORIGIN` and `X-Content-Type-Options: nosniff`,
  plus ours from `src/http/middleware/headers.rs` (global middleware,
  first of all): `Referrer-Policy: same-origin`, a `Permissions-Policy`
  denying camera, microphone, geolocation, payment and USB, and a
  `Content-Security-Policy` with `frame-ancestors 'self'; base-uri 'self';
  object-src 'none'`; `Strict-Transport-Security: max-age=31536000` only
  with an https `APP_URL` (no `includeSubDomains`: other hosts of the
  domain are not ours). A header the response already set wins.
* **[V]** Strict Content-Security-Policy (#272, `src/http/csp.rs`): built
  assets (production, CI, E2E) get `default-src`, `script-src`,
  `style-src`, `font-src`, `connect-src` and `form-action` `'self'`,
  `img-src 'self' data:`, the three directives above and
  `report-uri /csp-reports`; no `unsafe-inline` or `unsafe-eval`.
  `connect-src 'self'` covers the live server: the browser opens its
  socket on the page's own origin and the proxy hands `/app/…` to it
  (#277); CSP level 3 lets `'self'` match `ws:`/`wss:` of that origin.
  `form-action
  'self'` keeps OIDC working: its sign-in is a link, not a form. While the
  Vite dev server runs (`public/hot` exists and `APP_ENV=local`) only the three script-free
  directives stay, for its scripts and React Refresh's inline preamble.
  `POST /csp-reports` (global middleware after the zone network check,
  ahead of session, request token and second factor, so no route file
  changes) logs a report (target `csp`, one line, at most 2,000
  characters), without a session token, 16 KiB at most, 120 per address and
  minute (one NAT address serves a building); in zone V3 it is reached
  before the second factor, like the sign-in assets. No `report-to`: Chromium then ignores `report-uri` and batches
  through the Reporting API, which headless Chromium did not deliver. Inertia's
  progress bar would inject an inline `<style>`: `includeCSS: false`,
  its rules are in `resources/css/app.css`. Inertia's error dialog also
  injects a `<style>` that cannot be turned off: its rules are in `app.css`
  as well, and the blocked copy is reported.
* **[V]** Every Playwright test fails on a CSP violation in the browser
  console (auto fixture `cspGuard` in `e2e/tests/fixtures.ts`), so the page
  walk, the keyboard walk and every later spec run under the production
  policy; `e2e/tests/csp.spec.ts` shows that the guard sees a blocked
  inline script.

## Checks

| Rule | Check |
|---|---|
| Headers on every response | `every_response_carries_the_security_headers` walks fixed pages, errors, the static files, `/mcp`, every registered command over REST and every registered view prefix; `an_https_application_also_sends_hsts` |
| `/up` is the one exception | The framework answers it before any middleware; the same test pins it as a page without form or script |
| No debug page in production | `debug_in_production_stops_the_start`, unit test `debug_runs_only_in_development` |

# Zone V3

The V3 zone uses the same sign-in. Its IP range check and its second factor
once per session belong to #16; they need a middleware and a session flag,
which this design leaves room for (no remember-me cookie).

# Open

* [U] Who grants `staff` to an IdP account: an admin page or the roles
  slice; until then `user:create` or the database.
* The login page uses the shell's text table (`login.*` in
  `resources/js/i18n/de.ts`); the server-side messages in
  `src/http/handlers/auth/mod.rs` stay German constants in Rust [U] until
  the server has a text table.
* [U] The OIDC button and the callback messages have feature tests only;
  a Playwright test needs a stand-in identity provider in CI (with the
  compose work, #110).
