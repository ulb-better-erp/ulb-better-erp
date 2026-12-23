---
art: behoben
warum: Ein Push während einer gesperrten GitLab-Verbindung soll nicht verloren gehen.
---
Ist die Verbindung „gitlab“ gesperrt, bricht ein bereits eingereihter Pipeline-Import mit Fehler ab und lässt sich wiederholen, statt den Push still zu verwerfen. Merge Requests warten im Postausgang.
