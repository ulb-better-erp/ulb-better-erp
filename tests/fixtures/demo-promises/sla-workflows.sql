-- The VPN categories resolve within 16 and 4 service hours on their own
-- workflows, a general request within three days around the clock (#47).
SELECT (
    SELECT string_agg(
        name || ' / ' || (sla ->> 'resolve_minutes') || ' / ' || (sla -> 'clock' ->> 'kind')
            || ' / ' || coalesce((SELECT key FROM workflows WHERE id = workflow_id), '-'),
        ', ' ORDER BY name)
    FROM sla_categories
) = 'Allgemeine Anfrage / 4320 / always / -, VPN-Zugang / 960 / service_hours / vpn, '
    || 'VPN-Zugang für Gast / 240 / service_hours / vpn_gast'
