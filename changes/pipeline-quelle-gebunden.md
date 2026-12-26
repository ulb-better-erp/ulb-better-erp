---
art: behoben
warum: Die Datenklasse einer Pipeline darf nicht unter der Klasse der Daten liegen, die ihre Quelle tatsächlich lädt.
---
Eine Pipeline-Quelle muss eine als Quelle freigegebene API nennen. Liefert die API die Daten eines Katalog-Dienstes, muss die Quelle genau diesen Dienst angeben; liefert sie Daten fester Klasse, gilt mindestens diese Klasse.
