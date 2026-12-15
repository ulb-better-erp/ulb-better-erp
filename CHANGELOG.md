# Änderungen

## 26.12.1 (2026-12-15)

### Neu

- Unter „Änderungen“ in der Navigation steht, was sich in jeder Version geändert hat und warum. Ein Punkt zeigt neue Einträge an, bis Sie die Seite öffnen. Auch über die Schnittstelle und MCP lesbar.
  Warum: Wer mit der Plattform arbeitet, soll Änderungen im Team erklären können: nicht nur was neu ist, sondern auch weshalb.
- Abrufe aus GitLab und den Postfächern sowie GitLab-Webhooks laufen nur, solange die Anbindung für die Klasse der Daten freigegeben ist. Sonst ruhen sie, bis die Freigabe passt.
  Warum: Auch eingehende Daten (Abrufe, Webhooks) folgen der Freigabe der Anbindung.
- Jede Anbindung (GitLab, Mail, künftige) ist bis zu einer Vertraulichkeitsklasse freigegeben; Höheres wartet. Neue Anbindungen bekommen zuerst nur V1. Anheben müssen zwei Personen, senken darf eine. GitLab und Mail bleiben bei V2.
  Warum: Daten eines Dienstes gehen nur an externe Systeme, die für ihre Vertraulichkeitsklasse freigegeben sind.
- Anmeldung über das Organisationskonto (OpenID Connect) und, in Test- und Demo-Umgebungen, mit lokalem Konto. Ohne Anmeldung ist nur die Anmeldeseite erreichbar; Abmelden beendet die Sitzung.
  Warum: Alle melden sich mit ihrem bestehenden Organisationskonto an; lokale Konten erlauben Tests und Demos ohne diese Anbindung.
- Arbeitspakete eines Raums erscheinen als Karten. Ein Klick zeigt die Kurzinfo, „Groß öffnen“ die Vollseite mit Thread, Details, GitLab und Dateien nebeneinander. Die Detailansicht (Kurzansicht, unten angedockt, ganze Seite) ist wählbar und wird gemerkt.
  Warum: Arbeitspakete sollen erst klein als Kurzinfo und dann groß mit allem Zusammenhang zu sehen sein.
- Arbeitspakete lassen sich verknüpfen (blockiert, wird blockiert von, hängt zusammen mit); blockierte Karten zeigen „Blockiert“. Dazu kommen Checklisten und ein Verlauf mit Durchlaufzeit, Wartezeit, Flusseffizienz, Zeit je Spalte und den Ereignissen.
  Warum: Teams wollen Abhängigkeiten zwischen Arbeitspaketen sehen, Schritte abhaken und den Fluss ihrer Arbeit messen.
- Arbeitspakete (WI-…) werden als GitLab-Issues gespeichert. In der Plattform angelegte oder geänderte Pakete gehen nach GitLab, Änderungen aus GitLab kommen jede Minute zurück; die Historie zeigt jede Änderung mit Zeitpunkt.
  Warum: Teams sollen Arbeitspakete in der Plattform oder nur in GitLab pflegen können; beide Seiten zeigen denselben Stand.
- Neue Seite „Erklärung zur Barrierefreiheit“, auch ohne Anmeldung erreichbar und von jeder Seite verlinkt. Sie nennt den Stand, die noch nicht automatisch geprüften Anforderungen und die Ombudsstelle NRW.
  Warum: Öffentliche Stellen in NRW müssen erklären, wie barrierefrei ihre Angebote sind und wo Lücken bestehen.
- Mit Strg+K (Mac: Cmd+K) oder der Schaltfläche „Befehle“ öffnet sich eine Befehlspalette: Befehle der Seite, Einstellungen, Seiten und Einträge wie Räume, Arbeitspakete, Anfragen, Wiki-Seiten und Katalogeinträge. Mit „>“ nur Befehle. Die Suche oben zeigt jetzt Treffer.
  Warum: Wer weiß, wohin er will, soll ohne Klickwege dorthin kommen und Aktionen direkt auslösen können.
- Der Betrieb sieht fehlgeschlagene Zustellungen auch über die Programmierschnittstelle und MCP und kann sie dort neu anstoßen; dafür braucht es ein eigenes Recht an der Wurzel der Organisation.
  Warum: Fehlgeschlagene Zustellungen ließen sich bisher nur auf der Kommandozeile des Servers sehen und neu anstoßen.
- Betrieb: Superset, Airflow und ein Warehouse mit pg_ducklake lassen sich mit `compose.bi.yaml` neben der Plattform starten, getrennt von ihrer Datenbank und mit eigenen, automatisch erzeugten Zugangsdaten.
  Warum: Kennzahlen und Berichte brauchen eine eigene BI-Plattform, die Daten nach Vertraulichkeitsklasse getrennt hält.
- Auf der Seite eines Tickets oder Arbeitspakets öffnet der Chat direkt dessen Thread, mit Umschalter zum Raum-Chat. Die Eingabe kennt /raum, /thread und /hilfe, schlägt mit # Bezüge und mit @ Personen vor und zeigt neue Erwähnungen an.
  Warum: Wer an einem Ticket oder Arbeitspaket sitzt, soll ohne Umweg darüber chatten können.
- Wer im Chat mit @Name erwähnt wird, bekommt zusätzlich eine kurze Mail mit dem Raum und einem Link zum Chat. Die Mail enthält weder die Nachricht noch Namen. Ist das Mail-Bundle aus oder ohne SMTP, bleibt es bei der Benachrichtigung in der Plattform.
  Warum: Wer im Chat erwähnt wird, soll es auch mitbekommen, wenn die Plattform gerade nicht offen ist.
- Im Chat lassen sich Personen des Teams mit @Name erwähnen. Sie bekommen dazu eine Benachrichtigung, die sie als gelesen markieren können.
  Warum: Wer im Chat gebraucht wird, soll es mitbekommen, auch wenn der Raum gerade nicht offen ist.
- Chat pro Raum: rechts in der Chat-Spalte schreiben alle, die den Raum sehen. Gespräche zu einem Artefakt (etwa ORG-3) laufen als eigener Thread und erscheinen im Raum-Chat als Block, den Sie aufklappen. Neue Nachrichten erscheinen sofort ohne Neuladen: der Live-Dienst startet mit der Installation.
  Warum: Absprachen im Team sollen dort stehen, wo gearbeitet wird, statt in einem fremden Chat-Werkzeug.
- Die Plattform gibt es als kleines Container-Image ohne Shell. Der Befehl im Container ist die eigene Kommandozeile `ulb`; Geheimnisse wie der Anwendungsschlüssel können als Dateien übergeben werden.
  Warum: Ein kleines Image ohne Shell bietet Angreifern weniger Fläche und startet schneller; Geheimnisse als Dateien stehen nicht in Umgebungsvariablen.
- Jeder Raum hat jetzt den Bereich „Dateien“: eine sortierbare Liste mit Herkunft und Details, Hochladen und Herunterladen auf der Seite, über die Programmierschnittstelle und MCP.
  Warum: Teams hatten im Raum noch keinen Platz für ihre Dateien und mussten sie über andere Wege teilen.
- Auf jeder Seite stehen neben „Barrierefreiheit“ jetzt „Datenschutz“ und „Impressum“, auch ohne Anmeldung. Die Texte schreibt die Einrichtung selbst und legt sie als Textdateien beim Betrieb ab.
  Warum: Vor dem Betrieb mit echten Personen müssen Datenschutzhinweise und Impressum auf jeder Seite erreichbar sein.
- Datensicherung eingebaut: `ulb backup:create` sichert die Datenbank im laufenden Betrieb und prüft sie, `backup:restore` spielt sie ein. Vor jedem Update mit Datenbankänderungen wird gesichert; außerhalb der Entwicklung verweigert das Update ohne Sicherung.
  Warum: Ohne geprüfte Sicherung gingen bei einem Fehler oder einem missglückten Update alle Daten verloren.
- Neue Rechte „V2-Daten lesen“ und „V3-Daten lesen“ je Organisationseinheit sowie „Anbindungen freigeben“. Sie legen fest, wer Kennzahlen eines Dienstes sieht und bis zu welcher Klasse ein externes System Daten bekommt. Sichtbar wird das mit den Anbindungen und Kennzahlen in den folgenden Schritten.
  Warum: Anbindungen an Dienste und die Anzeige von BI-Daten richten sich nach der Daten-Vertraulichkeitsklasse des Dienstes.
- Eine Demo kann jetzt mit Keycloak starten: Alle Demo-Konten melden sich dann über „Mit dem Organisationskonto anmelden“ an. Im Betrieb bleibt Keycloak aus, dort trägt man den Anbieter der Einrichtung ein.
  Warum: Die Demo soll die Anmeldung über einen echten Identitätsanbieter zeigen, so wie später im Betrieb.
- In Demo- und Testumgebungen meldet man sich auf der Anmeldeseite mit einem Klick als eines der Demo-Konten an und wechselt in der Navigation unter „Demo: Ansicht als“ das Konto. In Produktion gibt es das nicht.
  Warum: Wer eine Demo-Instanz ansieht, soll ohne Passwort sehen können, was jede Rolle sieht.
- Neuer Befehl `ulb demo:seed`: füllt eine Demo-Instanz mit Beispielkonten, Organisation, Räumen und GitLab-Verknüpfungen. Er läuft nur in Demo- und Testumgebungen; das Passwort der neuen Konten wird einmal angezeigt.
  Warum: Eine Vorführ- oder Testinstanz soll sofort mit Beispieldaten gefüllt sein, ohne dass die Produktion sie je automatisch bekommt.
- Die Plattform startet mit `docker compose up` vollständig: Datenbank, Anwendung und Hintergrundaufgaben, Geheimnisse werden beim ersten Start erzeugt. Mit `docker compose --env-file demo.env up` startet eine Demo-Instanz mit Demodaten.
  Warum: Die Plattform soll sich mit einem Befehl starten lassen, auch auf einem Rechner mit höchstens 16 GB Arbeitsspeicher.
- Neu: Rechts neben einem Dokument zeigt ein Freigabe-Panel, welche Rolle verantwortlich ist, freigibt, gefragt oder informiert wird, und für jede Person, ob sie schon freigegeben hat. Je Artefakttyp gilt RACI oder DACI.
  Warum: Prüfende wollen die Freigaben rechts neben dem Dokument sehen, mit RACI oder DACI.
- Neu: Freigaberegeln binden eine Rolle an einen Artefakttyp, einen Raum oder beides. Wer ein Dokument geschrieben hat, kann es nicht freigeben. Workflows können einen Übergang erst nach allen Freigaben erlauben.
  Warum: Freigaben sollen Rollen folgen, die die Abteilung selbst einrichtet, je Typ und je Raum.
- Die Plattform verbindet sich mit dem GitLab der Abteilung (Adresse, Token aus einer Datei, Gruppe der Abteilung). Der Betrieb sieht den Zustand der Verbindung über API, MCP und `gitlab:health` und ordnet Organisationseinheiten den Gruppen zu: Abteilung, Teams, Projekte.
  Warum: GitLab ist der Speicher der Arbeitspakete; die Plattform braucht dafür eine eingerichtete GitLab-Instanz, deren Gruppen wie die Organisation geordnet sind.
- Erste lauffähige Grundlage der Plattform: eine Startseite und die Statusseite `/up` für den Betrieb in der Testumgebung.
  Warum: Der Betrieb braucht eine Adresse, mit der er automatisch prüfen kann, ob die Plattform läuft.
- Für Test- und Demo-Instanzen gibt es einen Lasttest: viele Testkonten melden sich an, lesen Seiten und Räume und legen Bereiche an. Er misst Durchsatz, Antwortzeiten und Fehlerquote.
  Warum: Die Plattform soll etwa 2.000 gleichzeitige Nutzer tragen; ohne Lasttest weiß niemand, ob sie das schafft.
- Die Plattform verschickt E-Mails über SMTP mit deutschen Vorlagen, liest Funktionspostfächer im Exchange, ohne sie zu verändern, und trägt ihre Termine in den Kalender eines Funktionskontos ein. Neue E-Mails gehen einmal an Bereiche wie die Tickets; Mail-Schleifen werden verhindert.
  Warum: Anfragen per E-Mail sollen in der Plattform ankommen, die Plattform soll selbst E-Mails verschicken, und ihre Termine sollen im Outlook-Kalender stehen.
- Zu jedem Arbeitspaket zeigt die Plattform die verknüpften Merge-Requests mit Status und Pipeline-Ergebnis sowie alle Umgebungen des Projekts samt Review-Apps. GitLab meldet Änderungen per Webhook in Sekunden; ein Abgleich jede Minute fängt verpasste Meldungen auf.
  Warum: Am Arbeitspaket soll sichtbar sein, wie weit die Umsetzung ist, ohne GitLab zu öffnen.
- Jeder Eintrag hat den Knopf „möglicherweise V4“: Der Eintrag verschwindet sofort für alle außer der Prüfrolle. Die Prüfrolle sieht sie unter /v4-flags und löscht sie oder senkt ihre Klasse.
  Warum: Daten der Klasse V4 dürfen wir nicht verarbeiten; wer sie entdeckt, muss sie sofort aus dem Blick nehmen können, bis die Prüfung entscheidet.
- Neue Oberfläche: links die Navigation mit Suche und „Mir zugewiesen“, rechts der Chat, den man einklappen kann. Hell ist Standard, dunkel per Schalter.
  Warum: Die Plattform soll so einfach wie Businessmap sein; der Chat bleibt sichtbar, damit Absprachen nicht in einem anderen Werkzeug verloren gehen.
- Die Organisation lässt sich als Baum abbilden: Direktion bis Team, dazu Institute mit eigenen Nutzern. Das Organigramm sehen alle; Mitglieder eines Instituts sieht nur das Institut und die Ebene darüber, außer bei Freigabe. Auch per KI-Assistent (MCP) nutzbar, mit denselben Rechten.
  Warum: Bibliothek und Institute arbeiten als zweischichtiges System: Daten werden zentral und dezentral gepflegt, ohne dass Institute ungewollt Personen anderer Institute sehen.
- Benachrichtigungen und Änderungen an andere Systeme (Mail, GitLab, Webhooks) gehen nicht mehr verloren: Sie werden nur verschickt, wenn die Änderung gespeichert ist, und bei Störungen bis zu einer Stunde lang wiederholt. Endgültig fehlgeschlagene Zustellungen sieht der Betrieb.
  Warum: Eine Mail oder GitLab-Änderung darf weder verloren gehen noch zu einer Änderung gehören, die nie gespeichert wurde.
- Jedes Team hat einen Raum: Er steht links in der Navigation unter „Räume“ und zeigt die Services des Teams. Board, Wiki, Dateien und Chat erscheinen dort, sobald diese Bereiche eingeschaltet sind. Räume anderer Institute bleiben unsichtbar.
  Warum: Teams brauchen einen gemeinsamen Ort für Board, Wiki, Dateien und Chat, statt zwischen mehreren Werkzeugen zu wechseln.
- Die Plattform lässt sich per KI-Assistent steuern: jede Funktion ist über die Programmierschnittstelle und über MCP erreichbar, mit den Rechten der angemeldeten Person. Funktionsbereiche lassen sich für die ganze Instanz oder einen Raum ein- und ausschalten; die Daten bleiben dabei erhalten.
  Warum: Die Plattform soll sich leicht über Schnittstellen und KI steuern lassen, und jede Einrichtung soll nur die Bereiche sehen, die sie nutzt.
- Rollen lassen sich selbst anlegen, umbenennen, löschen und Personen für eine Organisationseinheit zuweisen. Niemand kann mehr Rechte vergeben, als er selbst hat; eine Administration bleibt immer erhalten. Das Dezernat sieht ohne eigenes Recht keine Personen der Teams darunter.
  Warum: Jede Einrichtung legt ihre Rollen selbst fest; so passt die Plattform zu Bibliothek, Instituten und anderen Organisationen, ohne Rechte zu verschenken.
- Änderungen über die Programmierschnittstelle und MCP sind je Konto begrenzt, standardmäßig auf 60 pro Minute. Darüber kommt eine Bitte, kurz zu warten; Lesen bleibt unbegrenzt.
  Warum: Ein Skript oder KI-Assistent in einer Schleife konnte bisher beliebig viele Einträge auf einmal anlegen oder ändern.
- Auf DSGVO-Antrag lassen sich personenbezogene Werte im Verlauf eines Eintrags schwärzen. Die Werte werden zu „[gelöscht]“, die Änderung selbst bleibt sichtbar, und die Schwärzung steht als eigener Eintrag im Verlauf.
  Warum: Die DSGVO verlangt, personenbezogene Werte auf Antrag zu löschen; der Verlauf darf dabei nicht verfälscht werden.
- Katalogeinträge zeigen ihre Dokumentation aus dem GitLab-Repository (Markdown mit Navigation aus der mkdocs.yml, wie TechDocs bei Backstage). Anderswo gebaute Dokumentationsseiten werden verlinkt.
  Warum: Die Dokumentation eines Dienstes liegt in seinem Repository und soll ohne Umweg neben dem Katalogeintrag lesbar sein.
- Der Softwarekatalog liest die catalog-info.yaml aus den GitLab-Projekten der verknüpften Teams, alle 15 Minuten. Fehlt eine Datei oder lässt sie sich nicht lesen, bleiben ihre Einträge als verwaist stehen und die Seite sagt, warum. Jede Eintragsseite verlinkt die Datei in GitLab.
  Warum: Teams sollen ihre Dienste dort beschreiben, wo der Code liegt, ohne jede Datei einzeln anzumelden.
- Auf der Seite eines Katalogeintrags schlägt die Leitung des betreuenden Teams Änderungen über ein Formular vor. Die Plattform öffnet dafür einen Merge Request mit der geänderten catalog-info.yaml im GitLab-Projekt des Dienstes; übernommen wird sie erst nach dem Zusammenführen.
  Warum: Die Beschreibung eines Dienstes soll im Repository des Dienstes liegen, aber ohne YAML-Kenntnisse gepflegt werden können.
- Einträge im Softwarekatalog haben Zusatzangaben: Vertraulichkeitsklassen (V1 bis V3), betreuendes Team und Stakeholder mit ihrer Rolle. Die Leitung des betreuenden Teams pflegt sie direkt auf der Eintragsseite. Einträge der Klasse V3 erscheinen nur in der V3-Zone.
  Warum: Zu einem Dienst gehört mehr als seine catalog-info.yaml: wie schutzbedürftig er ist, wer ihn betreut und wer mitredet.
- Neuer Softwarekatalog: Dienste, Schnittstellen, Ressourcen und Systeme mit Besitzer, Lebenszyklus und Abhängigkeiten, filterbar und durchsuchbar. Jede Seite zeigt auch die catalog-info.yaml.
  Warum: Dienste, Schnittstellen und ihre Abhängigkeiten sollen an einer Stelle stehen, im selben Format wie bei Backstage.
- Tickets: Das Team setzt Status und Frist von Hand (eine Frist von Hand hat Vorrang vor der aus dem SLA), schreibt interne Notizen, die Anfragende nie sehen, und fügt Textbausteine mit Platzhaltern ausgefüllt ein.
  Warum: Das Serviceteam soll Tickets vollständig in der Plattform bearbeiten, mit Fristen und ohne dass interne Absprachen bei den Anfragenden landen.
- Tickets verteilen: In der Warteschlange zieht ein Teammitglied das älteste freie Ticket. Auf der Ticketseite übernimmt man ein Ticket oder gibt es zurück; die Abteilungsleitung leitet es an ein anderes Team weiter. Dort erscheinen auch Verteilungsvorschläge (später von der KI).
  Warum: Tickets sollen verteilt werden - das Team zieht, die Abteilungsleitung schiebt an Teams, Personen übernehmen selbst.
- Tickets: Ein Team öffnet für seinen Raum eine Anlaufstelle; unter „Anfragen“ schreiben alle Angemeldeten eine Anfrage an eine offene Anlaufstelle und sehen ihre Anfragen. Das Team sieht die Tickets seines Raums und antwortet direkt im Ticket. Anfragen per E-Mail folgen mit dem Mail-Gateway.
  Warum: Das Serviceteam soll Anfragen in der Plattform bearbeiten statt in OTRS, ohne Ladezeiten.
- Jede Änderung eines Eintrags landet unveränderlich in seinem Verlauf: wer, was, wann, vorher und nachher, mit GitLab-Zeit. Werte sieht nur, wer den Bereich sehen darf, in dem der Eintrag damals lag; sonst nur wer, was und wann.
  Warum: Wer etwas wann geändert hat, muss für Prüfungen und Auswertungen belegbar sein.
- Nummern wie ORG-3 werden überall zu Abzeichen: ein Klick zeigt eine Kurzinfo, „Groß öffnen“ führt zur Seite. Einträge lassen sich miteinander verknüpfen; die Verknüpfung steht auf beiden Seiten. Was Sie nicht sehen dürfen, bleibt einfacher Text.
  Warum: Nummern in Texten sollen ohne Suchen zum Eintrag führen, ohne Inhalte zu verraten, die jemand nicht sehen darf.
- Wikiseiten lassen sich mit Arbeitspaketen des Teams verknüpfen. Die Seite zeigt ihre Arbeitspakete mit deren Dateien, das Arbeitspaket zeigt seine Wikiseiten mit deren Dateien. Auch an Wikiseiten lassen sich Dateien anhängen.
  Warum: Eine Wikiseite beschreibt oft die Arbeit an bestimmten Arbeitspaketen; beide Seiten sollen einander und ihre Dateien zeigen.
- Jeder Teamraum hat ein Wiki. Seiten werden in der Plattform geschrieben und im GitLab-Wiki der Team-Gruppe gespeichert; Änderungen in GitLab erscheinen in der Plattform.
  Warum: Die Dokumentation eines Teams soll dort liegen, wo sein Raum liegt, und trotzdem in GitLab gespeichert bleiben.
- In einem Workflow lässt sich je Übergang eine Rückmeldung an die Anfragenden festlegen. Bei Tickets erscheint sie als Antwort des Teams und geht, wenn das Mail-Bundle eingerichtet ist, auch per Mail an die anfragende Person, egal ob der Übergang von Hand oder automatisch kam.
  Warum: Anfragende sollen erfahren, wenn sich bei ihrem Ticket etwas tut, ohne dass das Team jedes Mal selbst schreibt.
- Neu unter „Workflows“: Abläufe mit Zuständen, Übergängen, Bedingungen und Folgeaktionen; jede Änderung wird eine neue Version. Artefakttypen wie Tickets folgen einem Workflow, der Server prüft jeden Übergang auch über Schnittstelle und MCP.
  Warum: Dokumente brauchten feste Abläufe mit Zuständen und Freigaben, wie man sie aus Jira kennt.
- Mit `docker compose --profile v3 up` startet der geschützte Bereich V3 mit eigener Datenbank und eigenem Netz. Beide Bereiche laufen hinter einem Proxy; nur dessen Angaben zur Absenderadresse werden geglaubt.
  Warum: Der geschützte Bereich V3 braucht ein eigenes, abgeschottetes Netz, und gefälschte Absenderadressen dürfen weder Netzfilter noch Anmeldesperre umgehen.
- Betrieb: Der normale Bereich vergibt ein Lesekonto mit Schlüssel für den geschützten Bereich V3. Es darf nur lesen; jede ändernde Anfrage wird abgelehnt. V3 startet nur mit diesem Schlüssel. Die interne Adresse dafür lässt sich getrennt vom Link für den Browser einstellen.
  Warum: Der geschützte Bereich V3 soll Daten aus dem normalen Bereich nur lesen können, damit kein Weg zurück entsteht, über den V3 etwas verändert oder abfließen lässt.
- Geschützter Bereich V3: nur aus freigegebenen Netzen erreichbar, nur für Personen, denen die Administration den Zugang freigeschaltet hat, mit einmaligem Code nach der Anmeldung und rotem Band auf jeder Seite, auch beim Anmelden. Freigeschaltete finden links einen Eintrag hinein und zurück.
  Warum: Personal- und Forschungsdaten (V3) dürfen auch durch Bedienfehler nicht nach außen gelangen; deshalb liegen sie getrennt und besonders geschützt.

### Geändert

- Ist ein Bereich abgeschaltet, sind auch die Bereiche aus, die ihn zwingend brauchen, zum Beispiel Work-Items ohne GitLab-Anbindung. Die Meldung nennt den fehlenden Bereich.
  Warum: Jede Funktion soll für sich laufen; eine abgeschaltete Grundlage darf keine halb funktionierenden Seiten hinterlassen.
- Neues Aussehen nach dem Prototyp: Suche und Hell/Dunkel-Schalter in einer Kopfleiste, grauer Hintergrund mit weißen Flächen, Symbole in der Navigation, dichtere Schrift und ein dunkler Hauptknopf.
  Warum: Das Aussehen des früheren Prototyps ist das gewünschte; übernommen ist es so, dass die Regeln zur Barrierefreiheit halten.
- Betrieb: Die Anwendung arbeitet mit einem eigenen Datenbankkonto, das keine Tabellen besitzt; der Änderungsverlauf lässt sich damit weder abschalten noch löschen. Bestehende Installationen erhalten das Konto beim nächsten Start automatisch.
  Warum: Wer die Zugangsdaten der laufenden Anwendung hätte, könnte bisher den Änderungsverlauf in der Datenbank fälschen.
- Anmeldung, zweiter Faktor und Fehlerseite folgen dem dunklen Design; im dunklen Modus sind auch Eingabefelder und Bildlaufleisten dunkel. Die Fehlerseite erklärt den Fehler auf Deutsch und führt zur Startseite. Bei „Bewegung reduzieren“ entfallen Übergänge.
  Warum: Alle Seiten sollen dem gewählten Design folgen, Fehler auf Deutsch erklären und die Einstellung „Bewegung reduzieren“ beachten.
- Fehlermeldungen bei Anmeldung, zweitem Faktor und beim Verknüpfen von Einträgen gehören jetzt zu ihrem Eingabefeld und werden dort vorgelesen.
  Warum: Wer mit einem Bildschirmleser arbeitet, hörte bisher am fehlerhaften Feld nicht, was falsch war.
- Die Plattform erlaubt dem Browser nur noch Skripte, Stile und Verbindungen der eigenen Adresse. Verstöße meldet der Browser an die Plattform, die sie protokolliert.
  Warum: Eine strenge Inhaltsrichtlinie verhindert, dass eingeschleuster Code im Browser ausgeführt wird und Konten übernimmt.
- Updates der Datenbank laufen abgesichert: Es aktualisiert immer nur ein Prozess, und eine ältere Version startet nicht auf einer Datenbank, die eine neuere Version schon umgestellt hat.
  Warum: Bei mehreren Servern oder einem versehentlich älteren Programmstand darf ein Update die Datenbank nicht beschädigen.
- Im Produktivbetrieb startet die Plattform nur noch, wenn das Sitzungscookie ausschließlich über HTTPS gesendet wird; lokal unter localhost startet sie wie bisher.
  Warum: Unter einer echten Adresse ohne https würde das Sitzungscookie auch unverschlüsselt übertragen und ließe sich mitlesen.
- Die Plattform weist Browser an, nur noch verschlüsselt zu verbinden, Seitenadressen nicht an fremde Seiten weiterzugeben und Kamera oder Mikrofon nicht freizugeben.
  Warum: Vor dem Produktivbetrieb sollen Browser die Seiten nur verschlüsselt laden und keine Adressen an fremde Seiten weitergeben.
- Statt einer Informationsklasse hat jeder Katalogeintrag Vertraulichkeitsklassen für Daten, Softwarecode und Dokumentation, erweiterbar über den Doctype. Der Eintrag folgt der Klasse des Codes, die Dokumentation ihrer eigenen. Bisherige Werte gelten für alle drei.
  Warum: Daten, Softwarecode und Dokumentation eines Dienstes sind oft unterschiedlich vertraulich.
- Gesperrte Schaltflächen nennen beim Überfahren den Grund, warum sie gerade nicht gehen. Neben dem Suchfeld startet eine Schaltfläche „Suchen“ die Suche auch per Maus.
  Warum: Bisher war bei gesperrten Schaltflächen nicht erkennbar, warum sie nicht gehen.
- Im Verlauf stehen Personen, ob ändernd oder als Werte wie Zuständige, nur für die, die diese Person sehen dürfen, auch Namen aus GitLab. Alle anderen sehen, dass sich etwas geändert hat, aber nicht wer.
  Warum: Die Ebene darüber soll über den Verlauf nicht erfahren, welche Personen in den Teams darunter arbeiten.
- Die Klassen V1 bis V4 heißen auf der ganzen Plattform jetzt Vertraulichkeitsklassen statt Informationsklassen, etwa bei Räumen und Verweisen.
  Warum: Der Begriff der Fachabteilung ist Vertraulichkeitsklasse.
- Workflow-Übergänge löst nur das Team des Raums aus. Wer ein Ticket nur als anfragende Person sieht, sieht den Status, bekommt aber keine Schaltflächen für Übergänge.
  Warum: Anfragende sollen ihr Ticket nicht selbst weiterschalten oder schließen können.

### Behoben

- Antworten und Notizen an Tickets, Chat-Nachrichten und Kommentare an Dokumenten: Nach dem Senden wird das Feld nur noch geleert, wenn es noch den gesendeten Text enthält. Was während des Sendens getippt wurde, bleibt stehen.
  Warum: Wer während des Sendens schon weiterschreibt, soll seinen Text nicht verlieren.
- Kurzinfos und Verknüpfungen zeigen nichts mehr aus Räumen, in denen die zugehörige Funktion abgeschaltet ist.
  Warum: Eine Kurzinfo konnte Inhalte aus einem Raum zeigen, in dem die Funktion abgeschaltet ist.
- Lehnt die Plattform eine Eingabe über MCP ab, nennt die Antwort jetzt wie über REST jedes fehlerhafte Feld mit seinem Hinweis.
  Warum: KI-Werkzeuge über MCP erfuhren bei falschen Eingaben nicht, welches Feld falsch war, anders als über REST.
- Anfragen, Software-Katalog und Workflows stehen jetzt links in der Navigation. Jeder Raum zeigt zusätzlich die Bereiche „Arbeitselemente“ (Karten des Teams) und „Anfragen“ (Anfragen-Desk). Ein Workflow zeigt die Dokumente, die auf ihm laufen, mit Link zu Zustand und Freigaben.
  Warum: Einige Seiten waren nur über die Adresszeile erreichbar.
- Ein Raum, den Sie nicht sehen, antwortet immer mit „nicht gefunden“, auch wenn dort eine Funktion abgeschaltet ist.
  Warum: Wer einen Raum nicht sehen darf, konnte an der Antwort erkennen, dass es ihn gibt und welche Funktionen dort abgeschaltet sind.
