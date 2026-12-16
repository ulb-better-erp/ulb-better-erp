"""Tickets of the OPAC per day, state and channel: the demo of the medallion layers."""

from ulb_pipelines import pipeline, source, sql

pipeline(key="opac_tickets", title="OPAC tickets per day", schedule="@daily")


@source(api="/api/tickets", services=["component:default/opac"])
def bronze_tickets():
    """Tickets from the platform's REST API, one raw JSON document per row."""


@sql(layer="silver")
def silver_tickets(bronze_tickets):
    """One row per ticket with its day, state and channel."""
    return """
        SELECT
            (doc->>'id')::bigint AS id,
            (doc->>'created_at')::date AS day,
            doc->>'state' AS state,
            doc->>'channel' AS channel
        FROM {bronze_tickets}
        """


@sql(layer="gold")
def gold_opac_tickets_per_day(silver_tickets):
    """Tickets per day, state and channel (semantic model of #411)."""
    return """
        SELECT day, state, channel, count(*) AS ticket_count
        FROM {silver_tickets}
        GROUP BY day, state, channel
        """
