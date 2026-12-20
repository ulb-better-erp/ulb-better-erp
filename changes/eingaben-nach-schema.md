---
art: behoben
warum: Grenzen wie Muster, Länge, erlaubte Werte oder Mindestwerte standen nur in der Beschreibung eines Befehls und wurden nicht geprüft.
---
Jeder Befehl prüft seine Eingaben jetzt über REST und MCP gegen sein Schema: Ein Verstoß ergibt 422 mit dem Feldnamen und der Regel auf Deutsch, ohne den Wert zu wiederholen.
