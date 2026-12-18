---
art: geändert
warum: Ein übernommener Redis- oder Live-Container konnte bisher alle Geheimnisse lesen, auch den Anwendungsschlüssel.
---

Jeder Dienst im Docker-Betrieb liest nur noch die Geheimnisse, die er
braucht. Bestehende Installationen werden beim nächsten Start angepasst.
