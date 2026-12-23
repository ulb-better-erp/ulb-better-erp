---
art: behoben
warum: Eine Abfrage konnte über den Namen einer Tabelle eine Funktion aufrufen, die die Prüfung nicht sah.
---
Die Prüfung von Pipeline-SQL kennt jetzt jede Tabelle einer Abfrage: `FROM` liest nur Eingänge, Unterabfragen, WITH-Abfragen und wenige Tabellenfunktionen, und vor `.feld` steht nur ein Name, der überall für ganze Zeilen steht.
