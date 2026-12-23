---
art: geändert
warum: Daten eines V4-markierten Artefakts oder einer zurückgezogenen Pipeline dürfen in keiner Schicht des Warehouse bleiben.
---
Airflow löscht stündlich jede Tabelle, die keine deployte Pipeline mehr schreibt, samt DuckLake-Dateien. Technische Konten sehen V4-markierte Artefakte nie, auch nicht mit dem Prüfschlüssel.
