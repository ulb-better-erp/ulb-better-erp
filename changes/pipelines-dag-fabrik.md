---
art: neu
warum: Deployte Pipelines sollen in Airflow laufen, ohne dass jemand eigene DAGs schreibt.
---
Eine DAG-Fabrik macht aus jeder deployten Pipeline einen Airflow-DAG mit einer Aufgabe je Knoten. Die Zieltabellen kommen von der Plattform, Gold im Schema seiner Datenklasse. SQL darf nur Funktionen einer Positivliste aufrufen und nichts schreiben.
