---
art: neu
warum: Wer nur für die Kennzahlen eines Dienstes freigegeben ist, darf keine Rückschlüsse auf einzelne Datensätze ziehen können.
---

Wer für die Kennzahlen-Klasse, aber nicht für die Daten-Klasse eines Datensatzes freigegeben ist, bekommt im BI nur noch Aggregate. Gruppen mit weniger als fünf Zeilen fallen dabei weg; die Grenze lässt sich mit `ULB_BI_MIN_GROUP_ROWS` anheben.
