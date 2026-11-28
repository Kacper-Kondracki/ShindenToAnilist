#[cfg(target_os = "linux")]
#[path = "shinden_import/linux.rs"]
mod platform;
#[cfg(windows)]
#[path = "shinden_import/windows.rs"]
mod platform;

use std::{
    collections::HashSet,
    path::PathBuf,
    sync::atomic::{
        AtomicU64,
        Ordering,
    },
    time::Duration,
};

use serde::Deserialize;
use serde_json::{
    Value,
    json,
};
use shinden_to_anilist_grpc::{
    error::ServiceError,
    pb::ErrorKind,
};
use tauri::{
    AppHandle,
    Url,
    WebviewUrl,
    WindowEvent,
    webview::{
        NewWindowResponse,
        WebviewWindow,
        WebviewWindowBuilder,
    },
};
use tokio::{
    sync::{
        mpsc,
        oneshot,
    },
    time::{
        sleep,
        timeout,
    },
};
use tokio_util::sync::CancellationToken;

use super::browser_session::shinden_data_directory;

const INITIAL_LIMIT: usize = 99_999;
const FALLBACK_LIMIT: usize = 100;
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(30);
const REVEAL_DELAY: Duration = Duration::from_secs(6);
const VERIFICATION_TIMEOUT: Duration = Duration::from_secs(180);

struct ListUrls {
    official: Url,
    endpoint: Url,
    start: Url,
}

#[derive(Clone)]
struct ResourceObserver {
    urls: Vec<Url>,
    read_body: bool,
    events: mpsc::UnboundedSender<Result<BrowserResponse, ServiceError>>,
}

impl ResourceObserver {
    fn accepts(&self, url: &Url) -> bool {
        self.urls.iter().any(|expected| {
            url.origin() == expected.origin()
                && url.path() == expected.path()
                && (!self.read_body || url.query().is_some())
        })
    }

    fn send(&self, response: Result<BrowserResponse, ServiceError>) { let _ = self.events.send(response); }

    fn network_error(&self, reason: impl std::error::Error + Send + Sync + 'static) {
        self.send(Err(ServiceError::caused_by(
            if self.read_body {
                ErrorKind::ShindenHttp
            } else {
                ErrorKind::VerificationWindowFailed
            },
            "load Shinden in WebView",
            reason,
        )));
    }
}

struct BrowserResponse {
    url: Url,
    status: u16,
    cloudflare: bool,
    turnstile: bool,
    json: bool,
    body: Vec<u8>,
}

impl BrowserResponse {
    fn from_headers(url: Url, status: u16, header: impl Fn(&str) -> Option<String>) -> Self {
        Self {
            url,
            status,
            cloudflare: header("cf-mitigated").is_some_and(|v| v.trim().eq_ignore_ascii_case("challenge")),
            turnstile: status == 403 && header("x-sh-turnstile").is_some_and(|v| v.trim() == "1"),
            json: header("content-type").is_some_and(|v| {
                v.split(';')
                    .next()
                    .is_some_and(|v| v.trim().eq_ignore_ascii_case("application/json"))
            }),
            body: Vec::new(),
        }
    }

    fn ok(&self) -> bool { (200..300).contains(&self.status) }

    fn needs_verification(&self) -> bool { self.cloudflare || self.turnstile }
}

struct BrowserWindow {
    window: WebviewWindow,
    closed: CancellationToken,
}

impl BrowserWindow {
    async fn open(
        app: &AppHandle,
        data_directory: PathBuf,
        origin: &Url,
        verification: bool,
        observer: ResourceObserver,
    ) -> Result<Self, ServiceError> {
        static NEXT_WINDOW: AtomicU64 = AtomicU64::new(0);
        let label = format!("shinden-import-{}", NEXT_WINDOW.fetch_add(1, Ordering::Relaxed));
        let origin = origin.clone();
        let builder = WebviewWindowBuilder::new(
            app,
            label,
            WebviewUrl::External(Url::parse("about:blank").expect("valid blank URL")),
        )
        .title("Shinden – weryfikacja")
        .inner_size(960.0, 760.0)
        .min_inner_size(720.0, 600.0)
        .visible(false)
        .focused(false)
        .data_directory(data_directory)
        .on_navigation({
            let origin = origin.clone();
            #[cfg(target_os = "linux")]
            let frame_origin = verification.then(platform::verification_frame_origin);
            move |url| {
                #[cfg(target_os = "linux")]
                if frame_origin
                    .as_ref()
                    .is_some_and(|frame| platform::allows_verification_frame(url, frame))
                {
                    return true;
                }
                allows_main_navigation(url, &origin)
            }
        })
        .on_new_window(|_, _| NewWindowResponse::Deny);
        let builder = if verification {
            builder
        } else {
            builder.disable_javascript()
        };
        let window = builder
            .build()
            .map_err(|err| window_error("create Shinden WebView", err))?;
        let browser = Self {
            window,
            closed: CancellationToken::new(),
        };
        let closed = browser.closed.clone();
        browser.window.on_window_event(move |event| {
            if matches!(event, WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed) {
                closed.cancel();
            }
        });

        let (ready, result) = oneshot::channel();
        browser
            .window
            .with_webview(move |webview| {
                #[cfg(target_os = "linux")]
                if verification {
                    platform::restrict_main_frame(&webview, origin);
                }
                let _ = ready.send(platform::observe(webview, observer));
            })
            .map_err(|err| window_error("prepare Shinden WebView", err))?;
        result
            .await
            .map_err(|err| window_error("initialize Shinden WebView observers", err))??;
        Ok(browser)
    }
}

fn allows_main_navigation(url: &Url, origin: &Url) -> bool {
    url.as_str() == "about:blank" || url.origin() == origin.origin()
}

impl Drop for BrowserWindow {
    fn drop(&mut self) { let _ = self.window.destroy(); }
}

pub(super) async fn download(
    app: &AppHandle,
    user: &str,
    cancellation: &CancellationToken,
) -> Result<Vec<u8>, ServiceError> {
    let user = user
        .parse::<u64>()
        .ok()
        .filter(|id| *id > 0 && id.to_string() == user)
        .ok_or_else(|| ServiceError::new(ErrorKind::InvalidSourceUser, "invalid Shinden user ID"))?;
    let origin = shinden_origin();
    let urls = ListUrls {
        official: origin.join(&format!("/user/{user}/animelist")).unwrap(),
        endpoint: origin.join(&format!("/v1/lista/userlist/{user}/anime")).unwrap(),
        start: origin.join(&format!("/v1/lista/start/{user}/anime")).unwrap(),
    };
    let directory = shinden_data_directory(app)?;
    tokio::select! {
        biased;
        () = cancellation.cancelled() => Err(cancelled()),
        result = download_in_session(app, directory, &origin, &urls, user) => result,
    }
}

fn shinden_origin() -> Url {
    #[cfg(feature = "desktop-smoke-test")]
    if let Ok(value) = std::env::var("SHINDEN_DESKTOP_TEST_ORIGIN") {
        let url = Url::parse(&value).expect("parse Shinden test origin");
        assert_eq!(url.scheme(), "http");
        assert_eq!(url.host_str(), Some("127.0.0.1"));
        return url;
    }
    Url::parse("https://shinden.pl/").expect("valid Shinden origin")
}

fn verification_timeout() -> Duration {
    #[cfg(feature = "desktop-smoke-test")]
    if std::env::var_os("SHINDEN_DESKTOP_TEST_ORIGIN").is_some() {
        return Duration::from_secs(8);
    }
    VERIFICATION_TIMEOUT
}

async fn download_in_session(
    app: &AppHandle,
    directory: PathBuf,
    origin: &Url,
    urls: &ListUrls,
    user: u64,
) -> Result<Vec<u8>, ServiceError> {
    let (events, mut responses) = mpsc::unbounded_channel();
    let api = BrowserWindow::open(
        app,
        directory.clone(),
        origin,
        false,
        ResourceObserver {
            urls: vec![urls.endpoint.clone()],
            read_body: true,
            events,
        },
    )
    .await?;
    let mut requests = 0;
    let items = match download_pages(&api, &mut responses, urls, &mut requests).await? {
        Some(items) => items,
        None => {
            verify(app, directory, origin, urls).await?;
            download_pages(&api, &mut responses, urls, &mut requests)
                .await?
                .ok_or_else(|| {
                    ServiceError::new(
                        ErrorKind::VerificationWindowFailed,
                        "Shinden still requires verification after retrying the list",
                    )
                })?
        },
    };

    tracing::info!(
        user_id = user,
        entries = items.len(),
        requests,
        "Shinden list downloaded in browser session"
    );
    Ok(import_payload(items))
}

fn import_payload(items: Vec<Value>) -> Vec<u8> {
    serde_json::to_vec(&json!({
        "success": true,
        "message": "",
        "result": { "items": items }
    }))
    .expect("serialize Shinden list")
}

async fn download_pages(
    api: &BrowserWindow,
    responses: &mut mpsc::UnboundedReceiver<Result<BrowserResponse, ServiceError>>,
    urls: &ListUrls,
    requests: &mut usize,
) -> Result<Option<Vec<Value>>, ServiceError> {
    let pages = async {
        let mut list = ListPages::default();
        loop {
            let mut url = urls.endpoint.clone();
            url.query_pairs_mut()
                .append_pair("limit", &list.limit.to_string())
                .append_pair("offset", &list.items.len().to_string());
            *requests += 1;
            platform::navigate_api(&api.window, url.clone(), urls.official.clone())?;
            let mut response = next_response(responses).await?;
            while response.url != url {
                response = next_response(responses).await?;
            }
            if response.needs_verification() {
                return Ok(None);
            }
            if list.items.is_empty() && list.limit == INITIAL_LIMIT && matches!(response.status, 400 | 422) {
                list.limit = FALLBACK_LIMIT;
                continue;
            }
            if !response.ok() {
                return Err(list_http_error(response.status));
            }
            if list.append(&response.body)? {
                return Ok(Some(list.items));
            }
        }
    };
    tokio::select! {
        biased;
        () = api.closed.cancelled() => Err(ServiceError::new(ErrorKind::ShindenHttp, "Shinden download WebView closed")),
        result = timeout(DOWNLOAD_TIMEOUT, pages) => result.map_err(|_| {
            ServiceError::new(ErrorKind::DeadlineExceeded, "Shinden list download timed out")
        })?,
    }
}

async fn next_response(
    responses: &mut mpsc::UnboundedReceiver<Result<BrowserResponse, ServiceError>>,
) -> Result<BrowserResponse, ServiceError> {
    responses.recv().await.ok_or_else(|| {
        ServiceError::new(
            ErrorKind::ShindenHttp,
            "Shinden WebView stopped receiving responses",
        )
    })?
}

#[derive(Deserialize)]
struct ListPage {
    count: usize,
    items: Vec<Value>,
}

struct ListPages {
    items: Vec<Value>,
    ids: HashSet<u64>,
    total: Option<usize>,
    limit: usize,
}

impl Default for ListPages {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            ids: HashSet::new(),
            total: None,
            limit: INITIAL_LIMIT,
        }
    }
}

impl ListPages {
    fn append(&mut self, body: &[u8]) -> Result<bool, ServiceError> {
        let payload: Value = serde_json::from_slice(body).map_err(|err| {
            ServiceError::caused_by(ErrorKind::ShindenJson, "decode Shinden list page", err)
        })?;
        if payload
            .get("success")
            .is_some_and(|value| value == false || value.as_i64() == Some(0))
        {
            return Err(ServiceError::new(
                ErrorKind::ShindenApi,
                "Shinden rejected the list request",
            ));
        }
        let page = payload
            .get("result")
            .filter(|value| !value.is_null())
            .or_else(|| payload.get("data").filter(|value| !value.is_null()))
            .unwrap_or(&payload);
        let page: ListPage = ListPage::deserialize(page)
            .map_err(|err| ServiceError::caused_by(ErrorKind::ShindenJson, "read Shinden list page", err))?;
        let collected = self.items.len() + page.items.len();
        if page.count < collected
            || self.total.is_some_and(|total| total != page.count)
            || (page.items.is_empty() && collected < page.count)
        {
            return Err(ServiceError::new(
                ErrorKind::ShindenJson,
                "incomplete or inconsistent Shinden list",
            ));
        }
        self.limit = page.items.len();
        for item in page.items {
            if !item["titleId"].as_u64().is_some_and(|id| self.ids.insert(id)) {
                return Err(ServiceError::new(
                    ErrorKind::ShindenJson,
                    "invalid or repeated Shinden list entry",
                ));
            }
            self.items.push(item);
        }
        self.total = Some(page.count);
        Ok(collected == page.count)
    }
}

async fn verify(
    app: &AppHandle,
    directory: PathBuf,
    origin: &Url,
    urls: &ListUrls,
) -> Result<(), ServiceError> {
    let (events, mut responses) = mpsc::unbounded_channel();
    let browser = BrowserWindow::open(
        app,
        directory,
        origin,
        true,
        ResourceObserver {
            urls: vec![urls.start.clone(), urls.endpoint.clone()],
            read_body: false,
            events,
        },
    )
    .await?;
    tracing::info!(user_list = urls.official.path(), "Shinden verification opened");

    let verification = async {
        let cookies = platform::list_cookies(&browser.window, &urls.endpoint).await?;
        browser
            .window
            .navigate(urls.official.clone())
            .map_err(|err| window_error("open official Shinden list", err))?;
        let reveal = sleep(REVEAL_DELAY);
        tokio::pin!(reveal);
        let mut shown = false;
        let mut polling = tokio::time::interval(Duration::from_millis(250));
        polling.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                biased;
                () = browser.closed.cancelled() => return Err(cancelled()),
                response = next_response(&mut responses) => {
                    let response = response?;
                    if response.needs_verification() {
                        continue;
                    }
                    if response.ok() && response.json {
                        return Ok(());
                    }
                    if matches!(response.status, 403 | 404) {
                        return Err(list_http_error(response.status));
                    }
                }
                () = &mut reveal, if !shown => {
                    show_verification(&browser.window, &urls.official)?;
                    shown = true;
                }
                _ = polling.tick() => {
                    let current = timeout(Duration::from_millis(200), platform::list_cookies(&browser.window, &urls.endpoint)).await;
                    if let Ok(current) = current
                        && current?.iter().any(|value| !cookies.contains(value))
                    {
                        return Ok(());
                    }
                    if !shown && interaction_required(&browser.window).await {
                        show_verification(&browser.window, &urls.official)?;
                        shown = true;
                    }
                }
            }
        }
    };

    let result = tokio::select! {
        biased;
        () = browser.closed.cancelled() => Err(cancelled()),
        result = timeout(verification_timeout(), verification) => result.unwrap_or_else(|_| {
            Err(ServiceError::new(ErrorKind::DeadlineExceeded, "Shinden verification timed out"))
        }),
    };
    drop(browser);
    tracing::info!(
        user_list = urls.official.path(),
        accepted = result.is_ok(),
        "Shinden verification closed"
    );
    result
}

fn show_verification(window: &WebviewWindow, official: &Url) -> Result<(), ServiceError> {
    window
        .show()
        .map_err(|err| window_error("show Shinden verification", err))?;
    let _ = window.set_focus();
    tracing::info!(user_list = official.path(), "Shinden verification shown");
    Ok(())
}

fn is_list_cookie(name: &str, path: &str, domain: &str, url: &Url) -> bool {
    name == "sh_lp" && path == "/" && url.host_str() == Some(domain.trim_start_matches('.'))
}

async fn interaction_required(window: &WebviewWindow) -> bool {
    let (tx, rx) = oneshot::channel();
    let tx = std::sync::Mutex::new(Some(tx));
    let result = window.eval_with_callback(
        r#"(() => {
          const widget = document.querySelector('.lista-turnstile > div');
          if (!widget || widget.getBoundingClientRect().height === 0) return false;
          const style = getComputedStyle(widget);
          return style.visibility === 'visible' && style.opacity !== '0';
        })()"#,
        move |value| {
            if let Some(tx) = tx.lock().expect("WebView callback lock").take() {
                let _ = tx.send(value == "true");
            }
        },
    );
    result.is_ok() && matches!(timeout(Duration::from_millis(150), rx).await, Ok(Ok(true)))
}

fn list_http_error(status: u16) -> ServiceError {
    let kind = match status {
        403 => ErrorKind::SourceListPrivate,
        404 => ErrorKind::SourceListNotFound,
        _ => ErrorKind::ShindenHttp,
    };
    ServiceError::new(kind, format!("Shinden list HTTP {status}"))
        .with_http_status(reqwest::StatusCode::from_u16(status).ok())
}

fn window_error(context: &str, err: impl std::error::Error + Send + Sync + 'static) -> ServiceError {
    ServiceError::caused_by(ErrorKind::VerificationWindowFailed, context, err)
}

fn cancelled() -> ServiceError { ServiceError::new(ErrorKind::Cancelled, "Shinden import cancelled") }

#[cfg(test)]
mod tests {
    use shinden_to_anilist_grpc::pb;
    use tauri::Manager;

    use super::*;
    use crate::{
        commands::{
            export::export_xml,
            matching::match_source_list,
        },
        state::AppState,
    };

    #[test]
    fn verification_headers_take_precedence_and_plain_errors_keep_status() {
        let url = shinden_origin();
        let response = |status, name, value: &str| {
            BrowserResponse::from_headers(url.clone(), status, |key| {
                (key == name).then(|| value.to_string())
            })
        };
        assert!(response(503, "cf-mitigated", "challenge").needs_verification());
        assert!(response(403, "x-sh-turnstile", "1").needs_verification());
        assert!(!response(404, "x-sh-turnstile", "1").needs_verification());
        for (status, kind) in [
            (403, ErrorKind::SourceListPrivate),
            (404, ErrorKind::SourceListNotFound),
        ] {
            let failure = list_http_error(status).report();
            assert_eq!(failure.kind, i32::from(kind));
            assert_eq!(failure.http_status, Some(status.into()));
        }
    }

    #[test]
    fn pagination_requires_complete_unique_results() {
        let first = br#"{"result":{"count":2,"items":[{"titleId":1}]}}"#;
        for invalid in [
            &b"{"[..],
            br#"{"count":2,"items":[{"titleId":1}]}"#,
            br#"{"count":2,"items":[]}"#,
            br#"{"count":3,"items":[{"titleId":2}]}"#,
        ] {
            let mut pages = ListPages::default();
            assert!(!pages.append(first).unwrap());
            assert_eq!(pages.limit, 1);
            assert_eq!(
                pages.append(invalid).unwrap_err().report().kind,
                i32::from(ErrorKind::ShindenJson)
            );
        }
        let mut pages = ListPages::default();
        assert!(!pages.append(first).unwrap());
        assert!(
            pages
                .append(br#"{"data":{"count":2,"items":[{"titleId":2}]}}"#)
                .unwrap()
        );
        assert_eq!(pages.items.len(), 2);
    }

    #[tokio::test]
    async fn imported_snapshot_is_matched_exported_and_version_checked() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("database.jsonl");
        let export = dir.path().join("export.xml");
        std::fs::write(
            &database,
            include_str!("../../../frontend/tests/fixtures/desktop-db.jsonl"),
        )
        .unwrap();
        let app = tauri::test::mock_builder()
            .manage(AppState::new().unwrap())
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        let state = app.state::<AppState>();
        let load = || {
            state.service.load_database(pb::LoadDatabaseRequest {
                path: database.to_string_lossy().into_owned(),
            })
        };
        let database_version = load().await.unwrap().database_version;
        let mut pages = ListPages::default();
        assert!(
            pages
                .append(include_bytes!(
                    "../../../frontend/tests/fixtures/desktop-shinden.json"
                ))
                .unwrap()
        );
        let payload = import_payload(pages.items);
        let previous = state.start_source_fetch(1);
        let active = state.start_source_fetch(2);
        state.finish_source_fetch(1);
        assert!(state.service.import_shinden_list(&payload, &previous).is_err());
        let imported = state.service.import_shinden_list(&payload, &active).unwrap();
        let matched = match_source_list(app.state(), None).await.unwrap();
        assert_eq!(matched.source_version.0, imported.source_version);
        assert_eq!(matched.database_version.0, database_version);
        let results = serde_json::to_value(matched.results).unwrap();
        assert!(results[0]["winner"].is_null());
        assert_eq!(
            results[0]["candidates"][0]["finalScore"],
            results[0]["candidates"][1]["finalScore"]
        );
        let save = |source, database| {
            export_xml(
                app.state(),
                export.to_string_lossy().into_owned(),
                serde_json::from_value(json!([{"sourceId":"101","databaseId":"1","watchStatus":2}])).unwrap(),
                source,
                database,
            )
        };
        let source_version = Some(imported.source_version.into());
        let database_version = Some(database_version.into());
        assert!(save(None, database_version).await.is_err());
        assert!(save(source_version, None).await.is_err());
        assert!(!export.exists());
        save(source_version, database_version).await.unwrap();
        let exported = std::fs::read_to_string(&export).unwrap();
        assert!(exported.contains("<series_animedb_id>1</series_animedb_id>"));
        state.cancel_source_fetch(Some(2));
        assert!(active.is_cancelled());
        assert!(state.service.import_shinden_list(&payload, &active).is_err());
        let error = save(Some(0.into()), database_version).await.unwrap_err();
        assert_eq!(
            serde_json::to_value(error).unwrap()["kind"],
            i32::from(ErrorKind::SourceListChanged)
        );
        load().await.unwrap();
        let error = save(source_version, database_version).await.unwrap_err();
        assert_eq!(
            serde_json::to_value(error).unwrap()["kind"],
            i32::from(ErrorKind::DatabaseChanged)
        );
        assert_eq!(std::fs::read_to_string(&export).unwrap(), exported);
    }
}
