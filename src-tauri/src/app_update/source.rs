//! Die Bezugsquelle: Woher der Plugin-Updater bei einer Suche nach einer
//! neuen Version `latest.json` lädt. Sie fragt GitHub mit der Anmeldung aus
//! `gh` nach dem neuesten veröffentlichten, stabilen Release und gibt die
//! API-Adresse seines Assets `latest.json` mit den Headern für Suche und
//! Download heraus. So findet Kredr neue Versionen auch bei privatem
//! Repository. Das Token speichert Kredr nicht, und es steht in keinem
//! Originaltext eines Fehlers.

use std::future::Future;

use super::updater::{Failure, FailureCause};

/// Das neueste veröffentlichte, stabile Release; Entwürfe und
/// Vorabversionen liefert GitHub hier nicht.
const LATEST_RELEASE: &str = "https://api.github.com/repos/SirKashij/Kredr/releases/latest";
/// Der Name des Assets mit der Beschreibung der Version.
const MANIFEST: &str = "latest.json";

/// Woher der Plugin-Updater `latest.json` lädt, und mit welchen Headern. Das
/// Plugin gibt die Header an den Download des Installers weiter.
#[derive(Clone, PartialEq, Eq)]
pub struct Endpoint {
    /// Die API-Adresse des Assets `latest.json`.
    pub url: String,
    token: String,
}

impl Endpoint {
    /// Die Header für Suche und Download: die Anmeldung und der Wunsch nach
    /// dem Inhalt des Assets statt seiner Beschreibung.
    pub fn headers(&self) -> [(&'static str, String); 2] {
        [
            ("Authorization", format!("Bearer {}", self.token)),
            ("Accept", "application/octet-stream".to_string()),
        ]
    }

    /// `failure` ohne das Token.
    pub fn redact(&self, failure: Failure) -> Failure {
        Failure::new(failure.cause, redact(&failure.error, &self.token))
    }
}

/// Die Antwort von GitHub: Status und Inhalt.
struct Reply {
    status: u16,
    body: String,
}

/// Ermittelt den Endpunkt. `token` ist das Ergebnis von `gh auth token`, im
/// Fehlerfall mit dem Originaltext; `fetch` fragt eine Adresse mit dem Token
/// ab und scheitert nur am Netz, ebenfalls mit dem Originaltext.
async fn locate<Fetch, Fetching>(
    token: Result<String, String>,
    fetch: Fetch,
) -> Result<Endpoint, Failure>
where
    Fetch: FnOnce(&'static str, String) -> Fetching,
    Fetching: Future<Output = Result<Reply, String>>,
{
    let token = token.map_err(|error| Failure::new(FailureCause::Login, error))?;
    let failed = |cause, error: String| Failure::new(cause, redact(&error, &token));
    let reply = fetch(LATEST_RELEASE, token.clone())
        .await
        .map_err(|error| failed(FailureCause::Network, error))?;
    let rejected = |cause| {
        failed(
            cause,
            format!("GET {LATEST_RELEASE}: {} {}", reply.status, reply.body),
        )
    };
    match reply.status {
        200..=299 => {}
        401 | 404 => return Err(rejected(FailureCause::Login)),
        500..=599 => return Err(rejected(FailureCause::Network)),
        _ => return Err(rejected(FailureCause::Unknown)),
    }
    let release: serde_json::Value = serde_json::from_str(&reply.body)
        .map_err(|error| failed(FailureCause::Unknown, format!("{error}: {}", reply.body)))?;
    let url = release["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|asset| asset["name"] == MANIFEST)
        .and_then(|asset| asset["url"].as_str())
        .ok_or_else(|| {
            let tag = release["tag_name"].as_str().unwrap_or("?");
            failed(
                FailureCause::Unknown,
                format!("Release {tag} hat kein Asset {MANIFEST}"),
            )
        })?
        .to_string();
    Ok(Endpoint { url, token })
}

/// Ermittelt den Endpunkt mit dem echten `gh` und HTTP.
pub async fn locate_with_gh() -> Result<Endpoint, Failure> {
    let token = tauri::async_runtime::spawn_blocking(gh_auth_token)
        .await
        .unwrap_or_else(|error| Err(error.to_string()));
    locate(token, fetch).await
}

/// Das Token aus `gh auth token`, oder der Originaltext, warum es keines gibt.
fn gh_auth_token() -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    /// Kein Konsolenfenster für `gh`.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let output = std::process::Command::new("gh")
        .args(["auth", "token", "--hostname", "github.com"])
        .stdin(std::process::Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|error| format!("gh auth token: {error}"))?;
    let token = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if output.status.success() && !token.is_empty() {
        return Ok(token);
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    Err(format!("gh auth token: {}", stderr.trim()))
}

/// Fragt `url` bei der API von GitHub mit `token` ab.
async fn fetch(url: &'static str, token: String) -> Result<Reply, String> {
    ensure_crypto_provider();
    let response = reqwest::Client::builder()
        .user_agent(concat!("Kredr/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|error| error.to_string())?
        .get(url)
        .bearer_auth(token)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let status = response.status().as_u16();
    let body = response.text().await.map_err(|error| error.to_string())?;
    Ok(Reply { status, body })
}

/// Richtet für rustls den Anbieter ein wie der Plugin-Updater; ist schon
/// einer eingerichtet, bleibt er.
fn ensure_crypto_provider() {
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
}

/// `text` ohne `token`.
fn redact(text: &str, token: &str) -> String {
    if token.is_empty() {
        return text.to_string();
    }
    text.replace(token, "***")
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKEN: &str = "gho_geheim123";
    const MANIFEST_URL: &str = "https://api.github.com/repos/SirKashij/Kredr/releases/assets/302";

    fn release_with(assets: &[(&str, &str)]) -> String {
        let assets: Vec<_> = assets
            .iter()
            .map(|(name, url)| serde_json::json!({ "name": name, "url": url }))
            .collect();
        serde_json::json!({ "tag_name": "v0.8.0", "assets": assets }).to_string()
    }

    fn answer(status: u16, body: String) -> Result<Reply, String> {
        Ok(Reply { status, body })
    }

    /// Sucht mit `token`; GitHub antwortet mit `reply`.
    fn locate_with(
        token: Result<&str, &str>,
        reply: Result<Reply, String>,
    ) -> Result<Endpoint, Failure> {
        let token = token.map(str::to_string).map_err(str::to_string);
        tauri::async_runtime::block_on(locate(token, |_, _| async { reply }))
    }

    #[test]
    fn mit_token_und_latest_json_kommt_der_endpunkt_des_assets_mit_beiden_headern() {
        let body = release_with(&[
            (
                "Kredr_0.8.0_x64-setup.exe",
                "https://api.github.com/repos/SirKashij/Kredr/releases/assets/300",
            ),
            (MANIFEST, MANIFEST_URL),
        ]);
        let mut asked = None;
        let endpoint =
            tauri::async_runtime::block_on(locate(Ok(TOKEN.to_string()), |url, token| {
                asked = Some((url, token));
                async { answer(200, body) }
            }))
            .unwrap();
        assert_eq!(asked, Some((LATEST_RELEASE, TOKEN.to_string())));
        assert_eq!(endpoint.url, MANIFEST_URL);
        assert_eq!(
            endpoint.headers(),
            [
                ("Authorization", format!("Bearer {TOKEN}")),
                ("Accept", "application/octet-stream".to_string()),
            ]
        );
    }

    fn cause_of(result: Result<Endpoint, Failure>) -> FailureCause {
        result.err().expect("die Suche sollte scheitern").cause
    }

    #[test]
    fn fehlt_gh_ist_der_grund_die_anmeldung() {
        let result = locate_with(
            Err("program not found"),
            answer(200, release_with(&[(MANIFEST, MANIFEST_URL)])),
        );
        assert_eq!(cause_of(result), FailureCause::Login);
    }

    #[test]
    fn ist_gh_nicht_angemeldet_ist_der_grund_die_anmeldung() {
        let result = locate_with(
            Err("no oauth token found for github.com"),
            answer(200, release_with(&[(MANIFEST, MANIFEST_URL)])),
        );
        assert_eq!(cause_of(result), FailureCause::Login);
    }

    #[test]
    fn lehnt_github_mit_401_oder_404_ab_ist_der_grund_die_anmeldung() {
        for status in [401, 404] {
            let result = locate_with(
                Ok(TOKEN),
                answer(status, "{\"message\":\"Not Found\"}".into()),
            );
            assert_eq!(cause_of(result), FailureCause::Login, "{status}");
        }
    }

    #[test]
    fn ein_netzfehler_bleibt_ein_netzfehler() {
        let result = locate_with(Ok(TOKEN), Err("error sending request for url".into()));
        assert_eq!(cause_of(result), FailureCause::Network);
    }

    #[test]
    fn ein_release_ohne_latest_json_hat_einen_unbekannten_grund() {
        let body = release_with(&[("Kredr_0.8.0_x64-setup.exe", "https://api.github.com/x/300")]);
        let result = locate_with(Ok(TOKEN), answer(200, body));
        assert_eq!(cause_of(result), FailureCause::Unknown);
    }

    /// GitHub leitet den Download eines Assets auf einen anderen Host um.
    /// Der Client ist gebaut wie im Plugin-Updater. Beide Server haben
    /// denselben Port, damit nur der Host wechselt.
    #[test]
    fn bei_der_weiterleitung_geht_die_anmeldung_nicht_an_den_fremden_host() {
        const LIMIT: std::time::Duration = std::time::Duration::from_secs(10);
        let foreign = tiny_http::Server::http("127.0.0.2:0").unwrap();
        let port = foreign.server_addr().to_ip().unwrap().port();
        let api = tiny_http::Server::http(("127.0.0.1", port)).unwrap();

        let redirecting = std::thread::spawn(move || {
            let request = api
                .recv_timeout(LIMIT)
                .unwrap()
                .expect("die Anfrage an die API kam nicht an");
            let had_token = request
                .headers()
                .iter()
                .any(|h| h.field.equiv("Authorization"));
            let location = format!("http://127.0.0.2:{port}/asset");
            let header = tiny_http::Header::from_bytes("Location", location).unwrap();
            request
                .respond(tiny_http::Response::empty(302).with_header(header))
                .unwrap();
            had_token
        });
        let serving = std::thread::spawn(move || {
            let request = foreign
                .recv_timeout(LIMIT)
                .unwrap()
                .expect("die Weiterleitung kam nicht beim fremden Host an");
            let names: Vec<String> = request
                .headers()
                .iter()
                .map(|h| h.field.to_string())
                .collect();
            request
                .respond(tiny_http::Response::from_string("{}"))
                .unwrap();
            names
        });

        let endpoint = Endpoint {
            url: format!("http://127.0.0.1:{port}/asset"),
            token: TOKEN.to_string(),
        };
        ensure_crypto_provider();
        let status = tauri::async_runtime::block_on(async {
            let mut request = reqwest::ClientBuilder::new()
                .timeout(LIMIT)
                .build()
                .unwrap()
                .get(&endpoint.url);
            for (name, value) in endpoint.headers() {
                request = request.header(name, value);
            }
            request.send().await.unwrap().status()
        });

        assert!(status.is_success());
        assert!(
            redirecting.join().unwrap(),
            "api.github.com bekommt die Anmeldung"
        );
        let names = serving.join().unwrap();
        assert!(
            !names
                .iter()
                .any(|name| name.eq_ignore_ascii_case("Authorization")),
            "{names:?}"
        );
    }

    /// Gegen das echte GitHub, mit dem angemeldeten `gh`; läuft nur auf
    /// Wunsch: `cargo test --lib echtes_github -- --ignored --nocapture`.
    /// Das Asset `latest.json` kommt nach einer Weiterleitung auf einen
    /// anderen Host. Dass dieser die Anmeldung nicht bekommt, zeigt
    /// `bei_der_weiterleitung_geht_die_anmeldung_nicht_an_den_fremden_host`:
    /// Der fremde Host nimmt sie auch an, deshalb sieht man es hier nicht.
    #[test]
    #[ignore = "braucht Netz und ein angemeldetes gh"]
    fn echtes_github_liefert_latest_json_ueber_den_endpunkt() {
        let endpoint = tauri::async_runtime::block_on(locate_with_gh()).unwrap();
        let hosts = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen = hosts.clone();
        let policy = reqwest::redirect::Policy::custom(move |attempt| {
            seen.lock()
                .unwrap()
                .push(attempt.url().host_str().unwrap_or("").to_string());
            attempt.follow()
        });
        let (status, body) = tauri::async_runtime::block_on(async {
            let mut request = reqwest::ClientBuilder::new()
                .user_agent("tauri-plugin-updater")
                .redirect(policy)
                .build()
                .unwrap()
                .get(&endpoint.url);
            for (name, value) in endpoint.headers() {
                request = request.header(name, value);
            }
            let response = request.send().await.unwrap();
            (response.status(), response.text().await.unwrap())
        });
        println!("{} → {:?}: {status}", endpoint.url, hosts.lock().unwrap());
        assert!(status.is_success(), "{status}: {body}");
        let manifest: serde_json::Value = serde_json::from_str(&body).unwrap();
        println!("version {}", manifest["version"]);
        assert!(hosts
            .lock()
            .unwrap()
            .iter()
            .any(|host| host != "api.github.com"));
    }

    #[test]
    fn kein_fehlertext_enthaelt_das_token() {
        let echoes = [
            Err(format!("error sending request with Bearer {TOKEN}")),
            answer(401, format!("{{\"message\":\"Bad credentials {TOKEN}\"}}")),
            answer(200, format!("kein JSON {TOKEN}")),
            answer(500, TOKEN.to_string()),
        ];
        for reply in echoes {
            let failure = locate_with(Ok(TOKEN), reply).err().unwrap();
            assert!(!failure.error.contains(TOKEN), "{}", failure.error);
        }
    }
}
