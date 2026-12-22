# Certified dashboards

Files `<space>/<name>.json` in the format `ulb-dashboard/1`
(okf/architecture/bi-platform.md, #417). `<space>` is the space's name or
its team's name in lowercase with `-` for anything else (`Team 1.1.1` is
`team-1-1-1`). A test validates every file against the semantic layer;
`ulb bi:dashboards:import --author <e-mail>` imports them as certified
dashboards: read-only for persons, copy to edit. Demo dashboards are in
`bi/demo-dashboards/` and come only with `demo:seed`.
