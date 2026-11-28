use std::collections::HashSet;

use tauri::{
    Url,
    webview::{
        PlatformWebview,
        WebviewWindow,
    },
};
use webview2_com::{
    CoTaskMemPWSTR,
    Microsoft::Web::WebView2::Win32::*,
    NavigationCompletedEventHandler,
    ProcessFailedEventHandler,
    WebResourceResponseReceivedEventHandler,
    WebResourceResponseViewGetContentCompletedHandler,
};
use windows::{
    Win32::System::Com::IStream,
    core::{
        BOOL,
        HSTRING,
        Interface,
        PCWSTR,
        w,
    },
};

use super::{
    BrowserResponse,
    ResourceObserver,
    ServiceError,
    is_list_cookie,
    window_error,
};

pub(super) fn observe(webview: PlatformWebview, observer: ResourceObserver) -> Result<(), ServiceError> {
    register_observers(webview, observer)
        .map_err(|err| window_error("observe Shinden responses in WebView2", err))
}

fn register_observers(webview: PlatformWebview, observer: ResourceObserver) -> windows::core::Result<()> {
    // Tauri dispatches this closure to the WebView2 controller's UI thread.
    unsafe {
        let core = webview.controller().CoreWebView2()?;
        core.cast::<ICoreWebView2_8>()?.SetIsMuted(true)?;
        let failed = observer.clone();
        core.add_ProcessFailed(
            &ProcessFailedEventHandler::create(Box::new(move |_, _| {
                failed.network_error(std::io::Error::other("WebView2 renderer terminated"));
                Ok(())
            })),
            &mut 0,
        )?;
        let failed = observer.clone();
        core.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else {
                    return Ok(());
                };
                let mut success = BOOL::default();
                args.IsSuccess(&mut success)?;
                if !success.as_bool() {
                    let mut status = COREWEBVIEW2_WEB_ERROR_STATUS::default();
                    args.WebErrorStatus(&mut status)?;
                    if status != COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED
                        && !args
                            .cast::<ICoreWebView2NavigationCompletedEventArgs2>()
                            .and_then(|args| {
                                let mut http = 0;
                                args.HttpStatusCode(&mut http)?;
                                Ok(http != 0)
                            })
                            .unwrap_or(false)
                    {
                        failed.network_error(std::io::Error::other(format!(
                            "WebView2 navigation failed: {status:?}"
                        )));
                    }
                }
                Ok(())
            })),
            &mut 0,
        )?;
        core.cast::<ICoreWebView2_2>()?.add_WebResourceResponseReceived(
            &WebResourceResponseReceivedEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args
                    && let Err(err) = handle_response(args, &observer)
                {
                    observer.network_error(err);
                }
                Ok(())
            })),
            &mut 0,
        )?;
    }
    Ok(())
}

fn handle_response(
    args: ICoreWebView2WebResourceResponseReceivedEventArgs,
    observer: &ResourceObserver,
) -> windows::core::Result<()> {
    unsafe {
        let mut uri = CoTaskMemPWSTR::default();
        args.Request()?.Uri(uri.as_mut().as_pwstr())?;
        let Ok(url) = Url::parse(&uri.to_string()) else {
            return Ok(());
        };
        if !observer.accepts(&url) {
            return Ok(());
        }
        let response = args.Response()?;
        let mut status = 0;
        response.StatusCode(&mut status)?;
        let headers = response.Headers()?;
        let mut reply = BrowserResponse::from_headers(url, status as u16, |name| {
            let mut value = CoTaskMemPWSTR::default();
            let name = HSTRING::from(name);
            headers.GetHeader(&name, value.as_mut().as_pwstr()).ok()?;
            Some(value.to_string())
        });
        if !observer.read_body || !reply.ok() || reply.needs_verification() {
            observer.send(Ok(reply));
            return Ok(());
        }
        let observer = observer.clone();
        response.GetContent(&WebResourceResponseViewGetContentCompletedHandler::create(
            Box::new(move |result, stream| {
                match result.and_then(|()| read_content(stream)) {
                    Ok(body) => {
                        reply.body = body;
                        observer.send(Ok(reply));
                    },
                    Err(err) => observer.network_error(err),
                }
                Ok(())
            }),
        ))?;
    }
    Ok(())
}

fn read_content(stream: Option<IStream>) -> windows::core::Result<Vec<u8>> {
    let mut body = Vec::new();
    if let Some(stream) = stream {
        let mut buffer = [0u8; 16 * 1024];
        loop {
            let mut read = 0;
            // The buffer can hold exactly the byte count passed to IStream.
            unsafe { stream.Read(buffer.as_mut_ptr().cast(), buffer.len() as u32, Some(&mut read)) }.ok()?;
            if read == 0 {
                break;
            }
            body.extend_from_slice(&buffer[..read as usize]);
        }
    }
    Ok(body)
}

pub(super) fn navigate_api(window: &WebviewWindow, url: Url, referer: Url) -> Result<(), ServiceError> {
    let closed = window.clone();
    window
        .with_webview(move |view| {
            if let Err(err) = send_api_request(view, url, referer) {
                tracing::warn!(%err, "could not request Shinden list in WebView2");
                let _ = closed.destroy();
            }
        })
        .map_err(|err| window_error("request Shinden list in WebView2", err))
}

fn send_api_request(view: PlatformWebview, url: Url, referer: Url) -> windows::core::Result<()> {
    let headers = HSTRING::from(format!(
        "Accept: application/json\r\nCache-Control: no-cache\r\nReferer: {referer}\r\n"
    ));
    let url = HSTRING::from(url.as_str());
    // The request inherits the WebView2 profile's cookie store and network session.
    unsafe {
        let request = view
            .environment()
            .cast::<ICoreWebView2Environment2>()?
            .CreateWebResourceRequest(&url, w!("GET"), None::<&IStream>, PCWSTR(headers.as_ptr()))?;
        view.controller()
            .CoreWebView2()?
            .cast::<ICoreWebView2_2>()?
            .NavigateWithWebResourceRequest(&request)
    }
}

pub(super) async fn list_cookies(window: &WebviewWindow, url: &Url) -> Result<HashSet<String>, ServiceError> {
    let window = window.clone();
    let url = url.clone();
    tokio::task::spawn_blocking(move || {
        window
            .cookies_for_url(url.clone())
            .map(|cookies| {
                cookies
                    .iter()
                    .filter(|cookie| {
                        is_list_cookie(
                            cookie.name(),
                            cookie.path().unwrap_or_default(),
                            cookie.domain().unwrap_or_default(),
                            &url,
                        )
                    })
                    .map(|cookie| cookie.value().to_string())
                    .collect()
            })
            .map_err(|err| window_error("check Shinden list access", err))
    })
    .await
    .map_err(|err| window_error("check Shinden access task", err))?
}
