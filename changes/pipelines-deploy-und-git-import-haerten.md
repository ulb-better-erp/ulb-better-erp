---
art: behoben
warum: Freigabe und Git-Import von Pipelines sollen nur auf geprüfte Inhalte und auf Fakten von GitLab vertrauen.
---
Ein Deploy nennt die geprüfte Version; wer seit dem letzten Deploy eine Version gespeichert hat, deployt nicht. Gespeicherte Versionen werden vor dem Deploy und vor jedem Lauf neu geprüft. Der Git-Import nimmt Branch und Autor von GitLab.
