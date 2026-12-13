# Airflow DAGs of the BI platform

Mounted read-only into Airflow (`compose.bi.yaml`). One generic DAG factory
reads `bi/manifest.toml` (#376); no DAG carries its own logic
([BI platform](../../okf/architecture/bi-platform.md)).
