---
art: behoben
warum: Mit der Kennzahlen-Freigabe ließ sich eine zu kleine Gruppe aus dem Unterschied erlaubter Abfragen ablesen.
---
Wer für einen Datensatz nur die Kennzahlen-Freigabe hat, bekommt Abfragen nur noch beantwortet, wenn der Datensatz über alle seine Dimensionen und in der gefragten zeitlichen Feinheit keine Gruppe unter der Mindestgröße hat; sonst wird die ganze Abfrage abgelehnt, statt kleine Gruppen wegzulassen. Kleinste und größte Werte (min, max) gibt es mit dieser Freigabe nicht mehr.
