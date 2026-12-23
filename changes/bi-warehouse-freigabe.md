---
art: geändert
warum: Das Warehouse soll nur Daten bis zur Freigabe seiner Verbindung erhalten, wie jede andere Anbindung.
---
Airflow lädt eine Pipeline nur bis zur Freigabe der neuen Verbindung „bi-warehouse“ (Start V1). Vor dem Update Airflow-DAGs pausieren, danach „bi-warehouse“ mit vier Augen für V2 freigeben; sonst räumt der nächste Lauf alle V2-Tabellen ab.
