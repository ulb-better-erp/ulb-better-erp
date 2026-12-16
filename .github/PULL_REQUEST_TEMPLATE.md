## What changes

<!-- Part of #<issue>, never "Closes": the issue closes at acceptance (okf/ops/way-of-working.md) -->

## Checklist

- [ ] `Part of #<issue>` is above, or the label `kein-issue` (CI and docs only).
- [ ] Tests first: unit or feature tests for new logic, a Playwright test for every acceptance criterion a user can see.
- [ ] A changelog fragment in `changes/` or the label `kein-changelog`.
- [ ] Decisions in `okf/` as [E]/[V]/[U] with a source, and a new log file in `okf/log/`.
- [ ] A new bundle or rule: dependencies declared in `Bundle::depends_on`, on/off switch, abuse potential described on its OKF page.
- [ ] Final check by the Opus subagent with the skills code-review and security-review; a changed test carries `Test-change-approved-by: opus-review`.
- [ ] Reviewed with the code-review skill (`okf/ops/code-review.md`); every finding caught by a test first.
- [ ] No passwords, tokens, mail addresses or personal data.
