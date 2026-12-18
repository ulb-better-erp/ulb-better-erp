---
art: behoben
warum: Die Datenbank-Container liefen mit allen Standardrechten, und keine Prüfung hätte einen Container mit Zugriff auf den Server verhindert.
---

Alle Container der Installation laufen mit den kleinstmöglichen Rechten,
auch die Datenbanken. Jede Änderung an den Compose-Dateien wird darauf
geprüft, bevor sie ausgeliefert wird.
