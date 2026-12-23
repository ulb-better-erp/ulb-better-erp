---
art: behoben
warum: Der stündliche Aufräumlauf des Warehouse muss ohne Handgriff laufen.
---
Der Airflow-DAG „ulb_sweep“ startet nicht mehr pausiert. Tabellen, die keine deployte Pipeline mehr schreibt, verlassen das Warehouse damit wie vorgesehen jede Stunde.
