---
art: geändert
warum: Das Warehouse soll nur Daten bis zur Freigabe seiner Verbindung erhalten, wie jede andere Anbindung.
---
Airflow lädt eine Pipeline nur, wenn ihre Klasse für die neue Verbindung „bi-warehouse“ freigegeben ist (Start V1). Für V2-Pipelines braucht es eine Freigabe mit vier Augen; Tabellen darüber räumt der nächste Lauf ab.
