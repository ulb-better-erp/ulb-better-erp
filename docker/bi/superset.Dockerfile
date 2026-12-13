# Superset for the BI platform (okf/architecture/bi-platform.md, #375).
# The lean image has no database driver; Superset's own documentation
# recommends deriving from it and adding exactly what is needed: the
# Postgres driver for the metadata and the warehouse, Authlib for OIDC.
FROM apache/superset:6.1.0-lean@sha256:d9233127ac4794cfeb6707ca7aa8e3f0a90541ac5f4439b44d5144374c779a0a
USER root
RUN . /app/.venv/bin/activate \
    && uv pip install --no-cache psycopg2-binary==2.9.11 Authlib==1.9.11 \
    && python -c "import psycopg2, authlib"
USER superset
