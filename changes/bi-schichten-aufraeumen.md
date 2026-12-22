---
art: geändert
warum: Daten eines V4-markierten Artefakts oder einer zurückgezogenen Pipeline dürfen in keiner Schicht des Warehouse bleiben.
---
Airflow räumt das Warehouse stündlich auf: Jede Tabelle in Bronze, Silver und Gold, die keine deployte Pipeline mehr schreibt, wird gelöscht, aber nur, wenn Airflows Konto alle deployten Pipelines sieht. DuckLake vergisst die gelöschten Zeilen samt Dateien nach zwei bis drei Stunden. Technische Konten wie Airflows Zugang sehen V4-markierte Artefakte nie, auch nicht mit dem Prüfschlüssel.
