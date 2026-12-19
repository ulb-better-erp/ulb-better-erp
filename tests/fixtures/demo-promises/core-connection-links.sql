-- The OPAC (data class V2) is linked to GitLab (cleared for V2) and to
-- Grafana, which starts cleared for V1 only: the GitLab link carries data,
-- the Grafana link is suspended and shows as a problem (#369).
SELECT EXISTS (
    SELECT 1 FROM data_connection_links
    WHERE kind = 'gitlab' AND service = 'component:default/opac' AND suspended_since IS NULL
) AND EXISTS (
    SELECT 1 FROM data_connection_links
    WHERE kind = 'grafana' AND service = 'component:default/opac' AND suspended_since IS NOT NULL
        AND reason IS NOT NULL
)
