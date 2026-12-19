---
art: neu
warum: Eine Pipeline soll erst laufen, wenn eine zweite Person sie geprüft und freigegeben hat.
---
Pipeline-Versionen deployt immer eine zweite Person, nie die Autorin. Abgelehnt wird, wenn eine andere Pipeline schon dieselbe Tabelle schreibt oder Python-Knoten enthalten sind. Airflow liest die deployten Pipelines mit der Zieltabelle jedes Knotens.
