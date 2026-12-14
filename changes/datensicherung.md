---
art: neu
warum: Ohne geprüfte Sicherung gingen bei einem Fehler oder einem missglückten Update alle Daten verloren.
---

Datensicherung eingebaut: `ulb backup:create` sichert die Datenbank im laufenden Betrieb und prüft sie, `backup:restore` spielt sie ein. Vor jedem Update mit Datenbankänderungen wird gesichert; außerhalb der Entwicklung verweigert das Update ohne Sicherung.
