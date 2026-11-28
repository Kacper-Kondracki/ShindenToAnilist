use std::collections::HashSet;

use tauri::{
    Url,
    webview::{
        PlatformWebview,
        WebviewWindow,
    },
};
use tokio::sync::oneshot;
use webkit2gtk::{
    CookieManagerExt,
    URIRequest,
    URIRequestExt,
    URIResponseExt,
    WebResourceExt,
    WebViewExt,
    WebsiteDataManagerExt,
};

use super::{
    BrowserResponse,
    ResourceObserver,
    ServiceError,
    is_list_cookie,
    window_error,
};

pub(super) fn observe(webview: PlatformWebview, observer: ResourceObserver) -> Result<(), ServiceError> {
    let view = webview.inner();
    view.set_is_muted(true);
    let termination = observer.clone();
    view.connect_web_process_terminated(move |_, reason| {
        termination.network_error(std::io::Error::other(format!(
            "WebKit renderer terminated: {reason:?}"
        )));
    });
    view.connect_resource_load_started(move |_, resource, request| {
        let Some(url) = request.uri().and_then(|uri| Url::parse(&uri).ok()) else {
            return;
        };
        if !observer.accepts(&url) {
            return;
        }

        let failed = observer.clone();
        resource.connect_failed(move |_, err| failed.network_error(err.clone()));

        let observer = observer.clone();
        resource.connect_finished(move |resource| {
            let Some(response) = resource.response() else {
                return;
            };
            let status = response.status_code() as u16;
            let headers = response.http_headers();
            let mut reply = BrowserResponse::from_headers(url.clone(), status, |name| {
                headers.as_ref()?.one(name).map(|value| value.to_string())
            });
            if !observer.read_body || !reply.ok() || reply.needs_verification() {
                observer.send(Ok(reply));
                return;
            }
            let observer = observer.clone();
            resource.data(None::<&webkit2gtk::gio::Cancellable>, move |data| match data {
                Ok(data) => {
                    reply.body = data;
                    observer.send(Ok(reply));
                },
                Err(err) => observer.network_error(err),
            });
        });
    });
    Ok(())
}

pub(super) async fn list_cookies(window: &WebviewWindow, url: &Url) -> Result<HashSet<String>, ServiceError> {
    let (tx, rx) = oneshot::channel();
    let url = url.clone();
    window
        .with_webview(move |view| {
            let Some(manager) = view
                .inner()
                .website_data_manager()
                .and_then(|manager| manager.cookie_manager())
            else {
                let _ = tx.send(Err(window_error(
                    "check Shinden access",
                    std::io::Error::other("missing WebKit cookie manager"),
                )));
                return;
            };
            let request_url = url.clone();
            manager.cookies(
                request_url.as_str(),
                None::<&webkit2gtk::gio::Cancellable>,
                move |result| {
                    let result = result
                        .map(|cookies| {
                            cookies
                                .into_iter()
                                .filter_map(|mut cookie| {
                                    if is_list_cookie(
                                        &cookie.name()?,
                                        &cookie.path()?,
                                        &cookie.domain()?,
                                        &url,
                                    ) {
                                        return cookie.value().map(|value| value.to_string());
                                    }
                                    None
                                })
                                .collect()
                        })
                        .map_err(|err| window_error("check Shinden list access", err));
                    let _ = tx.send(result);
                },
            );
        })
        .map_err(|err| window_error("request Shinden cookies in WebKit", err))?;
    rx.await
        .map_err(|err| window_error("receive Shinden cookies in WebKit", err))?
}

pub(super) fn navigate_api(window: &WebviewWindow, url: Url, referer: Url) -> Result<(), ServiceError> {
    window
        .with_webview(move |view| {
            let request = URIRequest::new(url.as_str());
            if let Some(headers) = request.http_headers() {
                headers.replace("Accept", "application/json");
                headers.replace("Cache-Control", "no-cache");
                headers.replace("Referer", referer.as_str());
            }
            view.inner().load_request(&request);
        })
        .map_err(|err| window_error("request Shinden list in WebKit", err))
}
