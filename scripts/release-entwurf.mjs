// Legt das Release eines Tags als Entwurf an und ergänzt danach `latest.json`.
// Aufruf: node scripts/release-entwurf.mjs <tag> <ordner>
// Der Ordner enthält genau einen `*-setup.exe` und seine `.sig`. Repository und Token nimmt `gh`
// aus GH_REPO und GH_TOKEN. Ablauf und Format: docs/agents/release.md.
//
// Die Adresse in `latest.json` ist die API-Adresse des Installer-Assets. Seine ID gibt es erst nach
// dem Hochladen, deshalb kommt `latest.json` zuletzt. Bricht das Skript vorher ab, bleibt am
// Entwurf keine `latest.json`.
import { execFileSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";

function gh(args) {
  return execFileSync("gh", args, { encoding: "utf8", stdio: ["ignore", "pipe", "inherit"] });
}

function fail(message) {
  console.error(message);
  process.exit(1);
}

const [tag, dir] = process.argv.slice(2);
if (!tag || !dir) fail("Aufruf: node scripts/release-entwurf.mjs <tag> <ordner>");

const installers = readdirSync(dir).filter((name) => name.endsWith("-setup.exe"));
if (installers.length !== 1) {
  fail(`Erwartet genau einen Installer in ${dir}, gefunden: ${installers.length}.`);
}
const installer = join(dir, installers[0]);
const signatureFile = `${installer}.sig`;
if (!existsSync(signatureFile)) fail(`Signatur fehlt: ${signatureFile}`);

// Dass Tag und Version zusammenpassen, prüft schon der Job „bauen“.
const packageJson = new URL("../package.json", import.meta.url);
const { version } = JSON.parse(readFileSync(packageJson, "utf8"));

// Als Entwurf: Text und Vorabversion setzt die Person, bevor sie es veröffentlicht.
gh([
  "release",
  "create",
  tag,
  installer,
  signatureFile,
  "--draft",
  "--generate-notes",
  "--title",
  `Kredr ${version}`,
]);

const assets = JSON.parse(gh(["release", "view", tag, "--json", "assets"])).assets;
const matching = assets.filter((asset) => asset.name === basename(installer));
const url = matching.length === 1 ? matching[0].apiUrl : undefined;
if (!/^https:\/\/api\.github\.com\/repos\/[^/]+\/[^/]+\/releases\/assets\/\d+$/.test(url ?? "")) {
  fail(
    `Keine Asset-ID für ${basename(installer)} am Entwurf ${tag}: ${matching.length} passende Assets, Adresse ${url ?? "keine"}.`,
  );
}

// Der Updater sucht zuerst nach Plattform mit Installer-Art, dann nach Plattform allein.
const platform = { signature: readFileSync(signatureFile, "utf8").trim(), url };
const latest = {
  version,
  notes: "",
  pub_date: new Date().toISOString().replace(/\.\d{3}Z$/, "Z"),
  platforms: { "windows-x86_64": platform, "windows-x86_64-nsis": platform },
};
const latestFile = join(dir, "latest.json");
writeFileSync(latestFile, `${JSON.stringify(latest, null, 2)}\n`);
gh(["release", "upload", tag, latestFile]);
console.log(`Entwurf ${tag} mit latest.json angelegt: ${url}`);
