-- The demo project's catalog source belongs to Team 1.1.1 and links its GitLab project.
SELECT count(*) = 1 AND bool_and(u.name = 'Team 1.1.1' AND s.web_url = 'https://gitlab.example.test/ulb-demo/katalogdienste/katalog')
FROM catalog_sources s JOIN org_units u ON u.id = s.org_unit_id WHERE s.source = 'gitlab:9101'
