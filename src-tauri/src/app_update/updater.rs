//! Der Updater: Suche, Download mit Fortschritt und Installation einer
//! neuen Version. Die Fassung wählt ihn beim Start: die installierte
//! Fassung den Plugin-Updater mit `tauri-plugin-updater`, die
//! Entwicklungsfassung den vorgespielten Updater. Fehler kommen schon
//! eingeordnet heraus. Den geladenen Installer hält der Updater; ob er
//! bereitliegt, weiß nur der Zustand der Aktualisierung.

use std::collections::HashMap;
use std::future::Future;
use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_updater::{Update, UpdaterExt};

use super::{source, AppUpdates};

/// Warum eine Aktualisierung scheiterte, kurz genug für einen Satz.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FailureCause {
    /// GitHub war nicht erreichbar oder der Download brach ab.
    Network,
    /// Die Signatur des Installers passt nicht zum Kredr-Schlüssel.
    Signature,
    /// Der Installer ließ sich nicht starten.
    Installer,
    /// Kredr ist nicht bei GitHub angemeldet: `gh` fehlt oder ist nicht
    /// angemeldet, oder GitHub lehnt die Anmeldung ab.
    Login,
    /// Alles andere, etwa ein Schreibfehler auf der Platte.
    Unknown,
}

/// Ein Fehlschlag oder eine gescheiterte Suche: eingeordnet und mit dem
/// Originaltext.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Failure {
    pub cause: FailureCause,
    pub error: String,
}

impl Failure {
    pub fn new(cause: FailureCause, error: impl Into<String>) -> Self {
        Self {
            cause,
            error: error.into(),
        }
    }
}

/// Was eine Suche nach einer neuen Version ergab.
#[derive(Debug, PartialEq, Eq)]
pub enum SearchOutcome {
    /// Es gibt diese neue Version.
    Found(String),
    /// Kredr ist aktuell.
    Current,
    /// Die Suche scheiterte, mit eingeordnetem Grund und Originaltext.
    Failed(Failure),
    /// Die Entwicklungsfassung sucht nie; GitHub wurde nicht gefragt.
    Development,
}

/// Sucht von selbst mit `search` nach einer neuen Version, aber nur, solange
/// `enabled`, die Einstellung „Nach Aktualisierungen suchen“, an ist. Sonst
/// sucht sie nicht und ergibt `None`.
pub async fn auto_search_with<Search, Searching>(
    enabled: bool,
    search: Search,
) -> Option<SearchOutcome>
where
    Search: FnOnce() -> Searching,
    Searching: Future<Output = SearchOutcome>,
{
    if !enabled {
        return None;
    }
    Some(search().await)
}

/// Welche Fassung von Kredr läuft.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edition {
    /// `npm run tauri dev`: Sie fragt GitHub nie, damit sie sich nicht selbst
    /// mit der veröffentlichten Version überschreibt, und spielt eine
    /// Aktualisierung höchstens vor.
    Development,
    /// Die installierte Fassung.
    Installed,
}

impl Edition {
    /// Die laufende Fassung.
    pub fn current() -> Self {
        if cfg!(debug_assertions) {
            Self::Development
        } else {
            Self::Installed
        }
    }

    /// Der Updater dieser Fassung; die Entwicklungsfassung liest dafür die
    /// Umgebungsvariablen des vorgespielten Ablaufs.
    pub fn updater(self) -> Updater {
        match self {
            Self::Development => Updater::Simulated(SimulatedUpdater::from_env()),
            Self::Installed => Updater::Plugin(PluginUpdater::default()),
        }
    }
}

/// Der Updater, wie ihn die Fassung gewählt hat.
pub enum Updater {
    Plugin(PluginUpdater),
    Simulated(SimulatedUpdater),
}

impl Updater {
    /// Sucht nach einer neuen Version.
    pub async fn check<R: Runtime>(&self, app: &AppHandle<R>) -> SearchOutcome {
        match self {
            Self::Plugin(plugin) => plugin.check(app).await,
            Self::Simulated(simulated) => simulated.check(),
        }
    }

    /// Lädt `version` und prüft sie. `progress` erfährt, wie viele Bytes da
    /// sind, und von wie vielen, falls bekannt. Danach hält der Updater den
    /// Installer bis zur Installation.
    pub async fn download(
        &self,
        version: &str,
        progress: impl FnMut(u64, Option<u64>),
    ) -> Result<(), Failure> {
        match self {
            Self::Plugin(plugin) => plugin.download(version, progress).await,
            Self::Simulated(simulated) => simulated.download(progress).await,
        }
    }

    /// Startet den geladenen Installer von `version`. Der echte beendet
    /// Kredr dabei und kehrt nur mit einem Fehlschlag zurück; der
    /// vorgespielte kehrt auch ohne zurück, und das Angebot steht wieder.
    pub async fn install<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        version: &str,
    ) -> Result<(), Failure> {
        match self {
            Self::Plugin(plugin) => plugin.install(app),
            Self::Simulated(simulated) => simulated.install(app, version).await,
        }
    }
}

/// Der Schritt der Aktualisierung, in dem ein Fehler auftrat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// „Jetzt suchen“; eingeordnet wie der Download, denn beide fragen GitHub.
    Check,
    Download,
    Install,
}

/// Ordnet einen Fehler des Updaters aus `step` einem Grund zu.
pub fn failure_cause(error: &tauri_plugin_updater::Error, step: Step) -> FailureCause {
    use tauri_plugin_updater::Error;
    match error {
        Error::Minisign(_)
        | Error::Base64(_)
        | Error::SignatureUtf8(_)
        | Error::SignedVersionMismatch { .. }
        | Error::MissingSignedVersion => FailureCause::Signature,
        _ if step == Step::Install => FailureCause::Installer,
        // So meldet das Plugin, dass GitHub das Asset mit der Anmeldung ablehnt.
        Error::Network(message)
            if ["status: 401", "status: 404"]
                .iter()
                .any(|status| message.contains(status)) =>
        {
            FailureCause::Login
        }
        Error::Reqwest(_) | Error::Network(_) | Error::ReleaseNotFound => FailureCause::Network,
        _ => FailureCause::Unknown,
    }
}

impl Failure {
    /// Ein Fehler des Updaters aus `step`, eingeordnet.
    fn of_plugin(error: tauri_plugin_updater::Error, step: Step) -> Self {
        Self::new(failure_cause(&error, step), error.to_string())
    }
}

/// Der Plugin-Updater mit `tauri-plugin-updater`: fragt GitHub, lädt den signierten
/// Installer und startet ihn.
#[derive(Default)]
pub struct PluginUpdater {
    held: Mutex<Held>,
}

/// Was der Plugin-Updater zwischen den Schritten hält.
#[derive(Default)]
struct Held {
    /// Je gefundener Version das `Update` der letzten Suche, die sie fand.
    /// Nach Version, damit eine spätere Suche nicht austauscht, was der
    /// Zustand gerade anbietet oder lädt.
    found: HashMap<String, Update>,
    /// Der zuletzt geladene und geprüfte Installer mit seinem `Update`.
    /// Geschachtelt, damit der Plugin-Updater klein bleibt.
    installer: Option<Box<(Update, Vec<u8>)>>,
}

impl PluginUpdater {
    async fn check<R: Runtime>(&self, app: &AppHandle<R>) -> SearchOutcome {
        let endpoint = match source::locate_with_gh().await {
            Ok(endpoint) => endpoint,
            Err(failure) => return SearchOutcome::Failed(failure),
        };
        match ask_github(app, &endpoint).await {
            Ok(Some(update)) => {
                let version = update.version.clone();
                self.held
                    .lock()
                    .unwrap()
                    .found
                    .insert(version.clone(), update);
                SearchOutcome::Found(version)
            }
            Ok(None) => SearchOutcome::Current,
            Err(error) => {
                SearchOutcome::Failed(endpoint.redact(Failure::of_plugin(error, Step::Check)))
            }
        }
    }

    async fn download(
        &self,
        version: &str,
        mut progress: impl FnMut(u64, Option<u64>),
    ) -> Result<(), Failure> {
        let update = self.held.lock().unwrap().found.get(version).cloned();
        let Some(update) = update else {
            return Err(Failure::new(
                FailureCause::Unknown,
                format!("Version {version} wurde nicht gefunden"),
            ));
        };
        let mut done = 0u64;
        let bytes = update
            .download(
                |chunk, total| {
                    done += chunk as u64;
                    progress(done, total);
                },
                || {},
            )
            .await
            .map_err(|error| redact_with(&update, Failure::of_plugin(error, Step::Download)))?;
        self.held.lock().unwrap().installer = Some(Box::new((update, bytes)));
        Ok(())
    }

    /// Startet den Installer im Modus `passive`. Er beendet Kredr und startet
    /// es nach der Installation neu; unmittelbar davor merkt sich Kredr die
    /// offenen Fenster (`on_before_exit`). Scheitert der Start, gilt diese
    /// Notiz nicht mehr.
    fn install<R: Runtime>(&self, app: &AppHandle<R>) -> Result<(), Failure> {
        let installer = self.held.lock().unwrap().installer.take();
        let Some((update, bytes)) = installer.map(|installer| *installer) else {
            return Err(Failure::new(
                FailureCause::Installer,
                "Kein Installer geladen",
            ));
        };
        update.install(bytes).map_err(|error| {
            crate::projects::forget_windows_for_restart(app);
            Failure::of_plugin(error, Step::Install)
        })
    }
}

/// `failure` ohne das Token, mit dem `update` lädt.
fn redact_with(update: &Update, failure: Failure) -> Failure {
    let token = update
        .headers
        .get("Authorization")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .unwrap_or_default();
    Failure::new(failure.cause, source::redact(&failure.error, token))
}

/// Fragt GitHub über `endpoint` nach einer neuen Version. Das `Update`
/// behält dessen Header für den Download.
async fn ask_github<R: Runtime>(
    app: &AppHandle<R>,
    endpoint: &source::Endpoint,
) -> Result<Option<Update>, tauri_plugin_updater::Error> {
    let handle = app.clone();
    // Unter Windows beendet der Updater Kredr nach dem Start des Installers
    // mit `std::process::exit`; dabei schließt kein Fenster mehr regulär.
    // Vorher merkt sich Kredr die offenen Fenster für den Neustart mit der
    // Version, die gerade installiert wird, und räumt auf wie das Plugin ohne
    // eigenen Hook.
    let mut builder = app
        .updater_builder()
        .endpoints(vec![endpoint.url.parse()?])?;
    for (name, value) in endpoint.headers() {
        builder = builder.header(name, value)?;
    }
    let updater = builder
        .on_before_exit(move || {
            if let Some(target) = handle.state::<AppUpdates>().state().version {
                crate::projects::remember_windows_for_restart(&handle, &target);
            }
            handle.cleanup_before_exit();
        })
        .build()?;
    updater.check().await
}

/// Nennt diese Variable der Entwicklungsfassung eine Version, etwa `0.6.0`,
/// bietet der vorgespielte Updater sie an.
const SIMULATED_UPDATE: &str = "KREDR_SIMULATED_UPDATE";
/// Nennt diese Variable einen Grund (`network`, `signature`, `installer`,
/// `login`), scheitert der vorgespielte Ablauf daran: die ersten beiden beim
/// Download, `installer` bei der Installation und `login` schon bei der
/// Suche, wo der Grund auch im echten Ablauf entsteht.
const SIMULATED_FAILURE: &str = "KREDR_SIMULATED_FAILURE";
/// So lange braucht der vorgespielte Download für zehn Prozent.
const SIMULATED_PACE: Duration = Duration::from_millis(400);
/// So viele Schritte des Downloads braucht die vorgespielte Installation.
const SIMULATED_INSTALL_STEPS: u32 = 4;

/// Der vorgespielte Updater der Entwicklungsfassung: Er bietet eine Version
/// an, die nur zum Abnehmen der Oberfläche existiert, lädt sie vorgespielt
/// und läuft bei der Installation bis kurz vor den Installer. Dann verwirft
/// er die Notiz für den Neustart und kehrt zurück, ohne Neustart. Ohne
/// Version findet er nie etwas.
pub struct SimulatedUpdater {
    version: Option<String>,
    failure: Option<FailureCause>,
    /// So lange braucht ein Zehntel des Downloads.
    pace: Duration,
    /// Läuft, wo der echte Installer starten würde: nach der Notiz für den
    /// Neustart, bevor der Updater sie verwirft.
    installer: Option<Box<dyn Fn() + Send + Sync>>,
}

impl SimulatedUpdater {
    /// Bietet `version` an und scheitert an `failure`; ein Zehntel des
    /// Downloads dauert `pace`.
    pub fn new(version: Option<String>, failure: Option<FailureCause>, pace: Duration) -> Self {
        Self {
            version,
            failure,
            pace,
            installer: None,
        }
    }

    /// Lässt `installer` laufen, wo der echte Installer starten würde; so
    /// sieht ein Test, was dann bereitliegt.
    pub fn on_installer(mut self, installer: impl Fn() + Send + Sync + 'static) -> Self {
        self.installer = Some(Box::new(installer));
        self
    }

    /// Liest Version und Grund aus den Umgebungsvariablen.
    pub fn from_env() -> Self {
        let read = |name| std::env::var(name).ok().filter(|v: &String| !v.is_empty());
        let failure = read(SIMULATED_FAILURE).and_then(|name| simulated_cause(&name));
        Self::new(read(SIMULATED_UPDATE), failure, SIMULATED_PACE)
    }

    fn check(&self) -> SearchOutcome {
        if self.failure == Some(FailureCause::Login) {
            return SearchOutcome::Failed(simulated_failure(FailureCause::Login));
        }
        match &self.version {
            Some(version) => SearchOutcome::Found(version.clone()),
            None => SearchOutcome::Development,
        }
    }

    /// Lädt in zehn Schritten zu je zehn Prozent. Ein Fehlschlag im Netz
    /// oder an der Signatur kommt nach der Hälfte.
    async fn download(&self, mut progress: impl FnMut(u64, Option<u64>)) -> Result<(), Failure> {
        for tenth in 1..=10u64 {
            tokio::time::sleep(self.pace).await;
            if tenth > 5 {
                if let Some(cause @ (FailureCause::Network | FailureCause::Signature)) =
                    self.failure
                {
                    return Err(simulated_failure(cause));
                }
            }
            progress(tenth * 10, Some(100));
        }
        Ok(())
    }

    /// Schreibt die Notiz für den Neustart wie vor dem echten Installer und
    /// verwirft sie wieder; die Aufteilungen haben die Fenster vorher
    /// gespeichert.
    async fn install<R: Runtime>(&self, app: &AppHandle<R>, version: &str) -> Result<(), Failure> {
        tokio::time::sleep(self.pace * SIMULATED_INSTALL_STEPS).await;
        crate::projects::remember_windows_for_restart(app, version);
        if let Some(installer) = &self.installer {
            installer();
        }
        crate::projects::forget_windows_for_restart(app);
        match self.failure {
            Some(FailureCause::Installer) => Err(simulated_failure(FailureCause::Installer)),
            _ => Ok(()),
        }
    }
}

/// Der Grund zum Namen aus `SIMULATED_FAILURE`.
fn simulated_cause(name: &str) -> Option<FailureCause> {
    match name {
        "network" => Some(FailureCause::Network),
        "signature" => Some(FailureCause::Signature),
        "installer" => Some(FailureCause::Installer),
        "login" => Some(FailureCause::Login),
        _ => None,
    }
}

/// Ein vorgespielter Fehlschlag mit dem Originaltext, den der Updater dabei meldet.
fn simulated_failure(cause: FailureCause) -> Failure {
    let error = match cause {
        FailureCause::Network => "error sending request for url (https://github.com/SirKashij/Kredr/releases/download/v0.6.0/Kredr_0.6.0_x64-setup.exe)",
        FailureCause::Signature => "The signature verification failed: Signature verification failed",
        FailureCause::Installer => "Das System kann die angegebene Datei nicht finden. (os error 2)",
        FailureCause::Login => "gh auth token: no oauth token found for github.com. To get started with GitHub CLI, please run:  gh auth login",
        FailureCause::Unknown => "Failed to format date",
    };
    Failure::new(cause, error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn die_namen_aus_kredr_simulated_failure_ergeben_ihren_grund() {
        let cases = [
            ("network", Some(FailureCause::Network)),
            ("signature", Some(FailureCause::Signature)),
            ("installer", Some(FailureCause::Installer)),
            ("login", Some(FailureCause::Login)),
            ("unbekannt", None),
        ];
        for (name, cause) in cases {
            assert_eq!(simulated_cause(name), cause, "{name}");
        }
    }
}
