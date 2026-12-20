---
art: neu
warum: Damit deployte Pipelines in Airflow erscheinen, braucht Airflow einen sicheren Zugang zur Plattform.
---
Airflow liest die deployten Pipelines jetzt über den Proxy der Plattform. Das Token schreibt `bi:airflow-token` direkt in Airflows Volume, angezeigt wird es nie.
