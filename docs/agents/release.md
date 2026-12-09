# Release

Releases baut der Workflow [`release.yml`](../../.github/workflows/release.yml) auf GitHub, nicht der eigene Rechner. So stammt jeder veröffentlichte Installer nachvollziehbar aus dem getaggten Stand.

1. Version in `package.json`, `package-lock.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock` und `src-tauri/tauri.conf.json` erhöhen und über einen PR nach `main` bringen.
2. Auf `main` taggen und pushen: `git tag v0.4.0` und `git push origin v0.4.0`.
3. Der Workflow baut den Installer und legt ein Release als Entwurf an. Er bricht ab, wenn Tag und Version in `package.json` nicht zusammenpassen.
4. Auf GitHub Text prüfen, bei Bedarf „Pre-release“ setzen, veröffentlichen.

Der Installer ist nicht per Authenticode signiert; Windows SmartScreen warnt beim ersten Start. Das ist bewusst so entschieden, eine Signatur kostet Geld oder eine Bewerbung bei der SignPath Foundation.

## Dateien für die Aktualisierung

Installierte Fassungen aktualisieren sich über das Tauri-Updater-Plugin (ADR 0007). Dafür legt der Workflow neben `*-setup.exe` noch zwei Dateien zum Entwurf:

- `*-setup.exe.sig`: die Signatur des Installers.
- `latest.json`: Version, Datum, Signatur und die API-Adresse des Installer-Assets im selben Release.

`latest.json` hat dieses Format. Beide Plattformschlüssel tragen denselben Eintrag, denn der Updater sucht zuerst nach Plattform mit Installer-Art und dann nach Plattform allein:

```json
{
  "version": "0.8.0",
  "notes": "",
  "pub_date": "2026-12-08T20:09:39Z",
  "platforms": {
    "windows-x86_64": {
      "signature": "<Inhalt der .sig>",
      "url": "https://api.github.com/repos/SirKashij/Kredr/releases/assets/<id>"
    },
    "windows-x86_64-nsis": { "...": "derselbe Eintrag" }
  }
}
```

Die Asset-ID gibt es erst nach dem Hochladen. Deshalb arbeitet der Job `veroeffentlichen` über [`scripts/release-entwurf.mjs`](../../scripts/release-entwurf.mjs) in drei Schritten: Er legt den Entwurf mit Installer und `.sig` an, liest die ID des Installer-Assets aus und lädt `latest.json` nach. Findet er nicht genau einen Installer, bricht er ab, bevor er einen Entwurf anlegt. Findet er keine Asset-ID, bricht er nach dem Anlegen ab, und am Entwurf bleibt keine `latest.json`. Diesen Entwurf dann löschen und den Job neu starten.

Signiert wird mit dem minisign-Schlüssel des Updaters, nicht mit Authenticode. Den privaten Schlüssel und sein Passwort hält das Repository als Secrets `TAURI_SIGNING_PRIVATE_KEY` und `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. Eine Kopie liegt außerhalb von GitHub. Geht der Schlüssel verloren, kann keine installierte Fassung mehr automatisch aktualisieren.

Die Dateien entstehen nur im Workflow, denn nur er baut mit der Überlagerung `src-tauri/tauri.updater.conf.json`, die `createUpdaterArtifacts` einschaltet. Öffentlicher Schlüssel, Adresse der `latest.json` und Installationsmodus stehen unter `plugins.updater` in `tauri.conf.json`, weil das Plugin sie in jedem Build braucht. `npm run check`, `npm run tauri build` und `npm run installieren` brauchen deshalb keinen Schlüssel. Ein manueller Lauf des Workflows (`gh workflow run release.yml --ref <zweig>`) legt kein Release an, sondern lädt Installer und `.sig` als Artefakt `installer` hoch. `latest.json` entsteht nur beim Anlegen des Release.

Ab 0.8.0 laden installierte Fassungen `latest.json` und den Installer über die GitHub-API mit Anmeldung, denn das Repository ist privat (ADR 0009). Das löst die anonyme Bezugsquelle aus ADR 0007 ab. Sie fragen das neueste veröffentlichte, stabile Release ab, laden dessen Asset `latest.json` und danach den Installer von der Adresse darin, jeweils mit dem Token aus `gh auth token` und `Accept: application/octet-stream`. Solange das Release ein Entwurf oder als „Pre-release“ markiert ist, bietet Kredr die Version nicht an. Erst das Veröffentlichen gibt sie frei.

Von Hand prüfen lässt sich ein Entwurf so: `gh release download <tag> -p latest.json`, dann die Adresse darin mit `gh api -H "Accept: application/octet-stream" <url> > installer.exe` laden. Heraus kommt der Installer.

## Umstieg auf das private Repository

Fassungen bis 0.7.0 laden `latest.json` ohne Anmeldung über `releases/latest/download/latest.json`. Im privaten Repository bekommen sie dort nur 404. Deshalb gilt einmalig diese Reihenfolge:

1. 0.8.0 veröffentlichen, solange das Repository noch öffentlich ist. Ihre `latest.json` zeigt schon auf die API-Adresse, die auch ohne Anmeldung ladbar ist, solange das Repository öffentlich ist. So kommt jede 0.7.0 noch an 0.8.0.
2. Warten, bis alle Rechner auf 0.8.0 sind.
3. Erst dann das Repository auf privat stellen.

Ein Rechner, der dieses Fenster verpasst, installiert 0.8.0 einmal von Hand: `gh release download v0.8.0 -p "*-setup.exe"` und den Installer ausführen, oder im Repository `npm run installieren`. Danach aktualisiert er sich wieder selbst. Der Release-Text von 0.8.0 sagt das, und dass die Suche ab dieser Version ein angemeldetes `gh` braucht.

Fassungen bis 0.5.x kennen den Updater nicht. Der Release-Text der ersten Version mit Updater sagt deshalb: Wer 0.5.x oder älter nutzt, installiert diese Version einmal von Hand. Danach aktualisiert sich Kredr selbst.
