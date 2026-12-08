# Kredr bleibt privat

Das Repository bleibt für immer privat. Nur eine Person nutzt Kredr, auf mehreren eigenen Rechnern. Es läuft im GitHub-Free-Plan. Daraus folgt dreierlei:

- Das Ruleset „main schützen“ greift in privaten Repos des Free-Plans nicht. Secret Scanning und Push Protection gibt es dort ebenfalls nicht.
- CI läuft nur bei Pull Requests, nicht zusätzlich bei jedem Push auf `main`. Windows-Minuten zählen bei privaten Repos doppelt, und jeder Stand auf `main` kommt ohnehin über einen geprüften PR.
- Der Updater bezieht `latest.json` und den Installer über die GitHub-API mit der Anmeldung der Person. Der Kern holt bei jeder Suche das Token mit `gh auth token`, fragt das neueste veröffentlichte, stabile Release ab und lädt dessen Asset `latest.json` und danach den Installer, jeweils mit `Authorization: Bearer <token>` und `Accept: application/octet-stream`. Das Token speichert Kredr nicht, und es steht in keinem Protokoll und keinem Originaltext eines Fehlers. Fehlt `gh`, ist es nicht angemeldet oder antwortet GitHub mit 401 oder 404, scheitert die Aktualisierung mit dem Grund Anmeldung. Signaturschlüssel und Plugin bleiben wie in ADR 0007.

## Erwogene Alternativen

- **Updater entfernen, nur `npm run installieren`**: Jeder Rechner bräuchte dann einen Klon mit Rust- und Node-Werkzeugen und einen Build von mehreren Minuten pro Version. Verworfen, weil die Aktualisierung auf allen Rechnern von selbst kommen soll.
- **Eigenes, eingeschränktes Token** (fein granuliert, nur Lesen von Inhalten dieses Repos): Das wäre der kleinste Zugang. Verworfen, weil es auf jedem Rechner eingegeben, sicher gespeichert und vor dem Ablauf erneuert werden müsste. Die Anmeldung von `gh` liegt ohnehin auf jedem Rechner, und Kredr speichert sie nicht zusätzlich.
- **Öffentliches Repository nur für Installer**: Der Updater könnte anonym bleiben. Verworfen, weil die Installer und Release-Texte dann doch öffentlich wären und der Release-Workflow über zwei Repositories mit einem zusätzlichen Token schreiben müsste.

## Folgen

- Die Suche nach einer neuen Version braucht ein angemeldetes `gh`. Ohne Anmeldung nennt Kredr den Grund mit dem Hinweis auf `gh auth login`. Die Suche von selbst bleibt dabei stumm wie jede gescheiterte automatische Suche.
- Das Token reicht weiter als nötig: Es ist die volle Anmeldung von `gh`. In Kauf genommen, weil es nur an `api.github.com` gehen soll und nicht gespeichert wird. Dass GitHubs Weiterleitung auf den Download-Server `Authorization` nicht mitnimmt, ist beim Bau am echten Download zu bestätigen.
- Neuerungen öffnen die Release-Seite im Browser. Die zeigt nur an, wer dort bei GitHub angemeldet ist.
- Fassungen bis 0.7.0 laden anonym über `releases/latest/download/latest.json` und bekommen im privaten Repository 404. Der einmalige Umstieg steht in `docs/agents/release.md`: 0.8.0 veröffentlichen, solange das Repository noch öffentlich ist, und erst danach auf privat stellen.
- Was bis 0.7.0 öffentlich war, bleibt draußen: veröffentlichte Installer, Release-Texte und Klone und Forks des Quellcodes lassen sich nicht zurückholen.
- Ohne wirksames Ruleset kann `main` direkt beschrieben werden. Dass alles über PRs kommt, hält nur die Arbeitsweise, nicht GitHub. Ohne Push Protection fällt ein versehentlich committetes Secret nicht auf; dagegen hilft nur, Secrets nie ins Repository zu legen.
- Das README und die übrigen Dokumente richten sich nicht mehr an Fremde. Eine Sicherheitsrichtlinie für Meldungen von außen gibt es nicht mehr, denn private Repos haben keine Meldung von Sicherheitslücken.
