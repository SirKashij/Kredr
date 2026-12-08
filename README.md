# Kredr

Eine schlanke Werkbank für Claude-Code-Agenten unter Windows: mehrere Agenten in Terminals, die Dateien der Projekte und die Versionsverwaltung in einem Fenster, ohne das Gewicht eines vollen Editors.

Das Repository ist privat, und nur eine Person nutzt Kredr, auf mehreren eigenen Rechnern ([ADR 0009](docs/adr/0009-kredr-bleibt-privat.md)).

![Kredr mit drei Agenten: einer arbeitet mit zwei Subagenten, einer wartet auf eine Freigabe, einer ist fertig. Daneben eine Datei mit Syntaxhervorhebung.](docs/screenshot.png)

## Was Kredr kann

### Agenten und Terminals

- Neue Agenten per Tastenkürzel (`Ctrl+Shift+A`), Terminals mit PowerShell oder Git Bash (`` Ctrl+Shift+` ``).
- Die Agenten-Ansicht zeigt für jedes Terminal, ob sein Agent arbeitet, fertig ist oder auf eine Eingabe wartet, samt Subagenten. Der Status kommt aus Hooks von Claude Code; die Einstellungen von Claude Code liest und ändert Kredr nicht.
- Wartet ein Agent, meldet Kredr das über eine Windows-Benachrichtigung und das Symbol in der Taskleiste. Ein Klick führt zum richtigen Tab.
- `claude` in einem Terminal macht den Tab zum Agenten ([ADR 0006](docs/adr/0006-agenten-aus-dem-terminal-per-shell-funktion.md)). Endet die Sitzung, wird der Tab wieder ein Terminal.
- Schließt man ein Fenster, kommen die Agenten beim nächsten Öffnen mit ihren Gesprächen am selben Platz zurück, auch nach einem Neustart des Rechners ([ADR 0003](docs/adr/0003-agenten-fortsetzen-statt-weiterlaufen.md)).
- Terminal auf Basis von [xterm.js](https://xtermjs.org) mit WebGL.

### Workspaces und Hauptbereich

- Mehrere Projekte in einem Fenster bilden einen Workspace ([ADR 0004](docs/adr/0004-workspaces-intern-ohne-zusammenfuehren.md)): ein Explorer, eine Suche, Versionsverwaltung für jedes Repository, Agenten nach Projekt gruppiert.
- Der Hauptbereich lässt sich frei in Gruppen mit eigener Tab-Leiste teilen. Die Aufteilung wird je Projekt und Workspace gespeichert.
- Ein Projekt ist in genau einem Fenster offen; Fenster gibt es beliebig viele.

### Dateien und Versionsverwaltung

- Explorer mit Git-Farben, Schnellöffnen (`Ctrl+P`) und Suche über alle Projekte des Fensters.
- Dateiansicht mit Syntaxhervorhebung und einfachen Änderungen ([Monaco](https://microsoft.github.io/monaco-editor/)), Markdown-Vorschau und Bildbetrachter.
- Änderungen prüfen, vormerken und committen, Diff, Verlauf, Branches und Synchronisieren mit GitHub.

### Windows

- „Mit Kredr öffnen“ im Kontextmenü des Explorers und der Befehl `kredr .` in jedem Terminal.
- Oberfläche auf Deutsch und Englisch.

## Installieren

Im Repository:

```powershell
npm run installieren
```

Das Skript baut den Installer aus dem aktuellen Stand und installiert ihn still für die angemeldete Person, ohne Administratorrechte. Läuft Kredr noch, wartet es, bis Kredr geschlossen ist, und startet es danach neu.

Der Installer trägt „Mit Kredr öffnen“ ins Kontextmenü des Explorers ein und legt einen Ordner mit dem Befehl `kredr` in den `PATH` der Person. Die Deinstallation (Windows-Einstellungen → Apps) entfernt beides wieder.

### Aktualisierung

Installierte Fassungen suchen beim Start und alle 3 Stunden nach einer neuen Version und bieten sie an. Installiert wird erst nach „Jetzt aktualisieren“. Weil das Repository privat ist, fragt Kredr GitHub mit der Anmeldung von `gh` ([ADR 0009](docs/adr/0009-kredr-bleibt-privat.md)). Ohne Anmeldung einmal `gh auth login` ausführen. Releases baut der Workflow `release.yml`, siehe [`docs/agents/release.md`](docs/agents/release.md).

### Voraussetzungen

| Was | Wofür |
| --- | --- |
| Windows 11 | Kredr läuft nur unter Windows 11. |
| [Claude Code](https://docs.claude.com/claude-code) | „Neuer Agent“. Der Startbefehl lässt sich in den Einstellungen ändern. |
| [Git](https://git-scm.com/download/win) | Versionsverwaltung und Git Bash. Alles andere geht auch ohne Git. |
| [GitHub CLI](https://cli.github.com) (`gh`), angemeldet | Suche nach einer neuen Version und Download. |

## Tastenkürzel

Die Kürzel folgen den Standardkürzeln von VS Code unter Windows.

| Kürzel | Aktion |
| --- | --- |
| `Ctrl+Shift+A` | Neuer Agent |
| `` Ctrl+Shift+` `` | Neues Terminal |
| `Ctrl+P` | Datei schnell öffnen |
| `Ctrl+B` | Seitenleiste ein/aus |
| `Ctrl+Shift+E` / `F` / `G` | Explorer / Suche / Versionsverwaltung |
| `Ctrl+\` | Nach rechts teilen |
| `Ctrl+K`, `Ctrl+\` | Nach unten teilen |
| `Ctrl+1` … `Ctrl+8` | Zu Gruppe 1 bis 8 |
| `Ctrl+K`, `Ctrl+Pfeil` | Zur Gruppe in dieser Richtung |
| `Alt+Pfeil` | Nächste / vorige Gruppe |
| `Ctrl+Tab` / `Ctrl+PgDn` | Nächster Tab |
| `Ctrl+Shift+Tab` / `Ctrl+PgUp` | Voriger Tab |
| `Ctrl+W` / `Ctrl+F4` | Tab schließen |
| `Ctrl+,` | Einstellungen |

## Entwickeln

### Voraussetzungen

- [Node.js](https://nodejs.org) 24
- [Rust](https://rustup.rs) (stable) mit `rustfmt` und `clippy`
- Die [Tauri-Voraussetzungen für Windows](https://tauri.app/start/prerequisites/) (Microsoft C++ Build Tools, WebView2)

### Befehle

```powershell
npm install

npm run tauri dev     # Entwicklungsfassung starten
npm run check         # alles prüfen wie CI: Formatierung, Typen, Tests, Build, Clippy
npm run format        # Oberfläche und Kern formatieren
npm run tauri build   # Installer bauen (src-tauri/target/release/bundle/nsis/)
npm run installieren  # bauen und über die eigene Installation installieren
```

> [!TIP]
> Blockiert die Ausführungsrichtlinie von PowerShell `npm.ps1`, `npm.cmd` statt `npm` aufrufen.

CI läuft nur bei Pull Requests, nicht bei Pushes auf `main` (ADR 0009).

### Aufbau

| Ordner | Inhalt |
| --- | --- |
| [`src/`](src) | Oberfläche: React 19, TypeScript, Vite, Vitest |
| [`src-tauri/`](src-tauri) | Kern: Rust und Tauri 2 – Terminals, Agentenstatus, Projektdateien, Versionsverwaltung, Workspaces, Aktualisierung |
| [`docs/adr/`](docs/adr) | Architekturentscheidungen |
| [`docs/agents/`](docs/agents) | Abläufe für Agenten: Issues, Integration, Release |
| [`GLOSSARY.md`](GLOSSARY.md) | Die Begriffe von Code, Oberfläche und Issues |

## Drittsoftware

Kredr baut auf [Tauri](https://tauri.app), [xterm.js](https://xtermjs.org), [Monaco](https://microsoft.github.io/monaco-editor/), [portable-pty](https://github.com/wezterm/wezterm/tree/main/pty) und [ripgrep](https://github.com/BurntSushi/ripgrep) (`ignore`, `grep-searcher`). Alle mitgelieferten Pakete und ihre Lizenzen stehen in Kredr unter Einstellungen → Lizenzen von Drittsoftware; `npm run build` sammelt sie in `dist/THIRD_PARTY_LICENSES.txt`.
