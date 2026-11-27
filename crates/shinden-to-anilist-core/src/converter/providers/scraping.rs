use std::{
    fmt,
    num::NonZeroU32,
    sync::Arc,
};

use compact_str::{
    CompactString,
    ToCompactString,
};
use governor::{
    DefaultDirectRateLimiter,
    Quota,
    RateLimiter,
};
use reqwest::{
    Client,
    Response,
    header::{
        CONTENT_TYPE,
        ORIGIN,
        REFERER,
        USER_AGENT,
    },
};
use scraper::{
    ElementRef,
    Selector,
};
use tracing::debug;

use crate::converter::common::AnimeId;

const DEFAULT_USER_AGENT: &str =
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/149.0.0.0 Safari/537.36";

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub(crate) struct ScrapeOptions {
    pub(crate) requests_per_second: u32,
    pub(crate) burst_size: u32,
    pub(crate) max_concurrent_detail_requests: usize,
    pub(crate) request_attempts: usize,
    pub(crate) fail_on_detail_error: bool,
}

impl Default for ScrapeOptions {
    fn default() -> Self {
        Self {
            requests_per_second: 20,
            burst_size: 20,
            max_concurrent_detail_requests: 8,
            request_attempts: 3,
            fail_on_detail_error: true,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct ScrapeClient {
    client: Client,
    base_url: CompactString,
    limiter: Arc<DefaultDirectRateLimiter>,
    attempts: usize,
}

#[derive(Debug)]
pub(crate) struct RetryExhausted {
    pub(crate) path: CompactString,
    pub(crate) attempts: usize,
    pub(crate) source: reqwest::Error,
}

impl fmt::Display for RetryExhausted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "request to {} failed after {} attempts",
            self.path, self.attempts
        )
    }
}

impl std::error::Error for RetryExhausted {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> { Some(&self.source) }
}

impl ScrapeClient {
    pub(crate) fn new(client: Client, base_url: impl Into<CompactString>, options: ScrapeOptions) -> Self {
        let requests_per_second = non_zero(options.requests_per_second);
        let burst_size = non_zero(options.burst_size);
        let quota = Quota::per_second(requests_per_second).allow_burst(burst_size);

        Self {
            client,
            base_url: trim_trailing_slash(base_url.into()),
            limiter: Arc::new(RateLimiter::direct(quota)),
            attempts: options.request_attempts.max(1),
        }
    }

    pub(crate) fn url(&self, path: &str) -> String { join_url(&self.base_url, path) }

    pub(crate) async fn get_html(&self, path: &str) -> Result<String, RetryExhausted> {
        self.request_html(path, |client, url| {
            client.get(url).header(USER_AGENT, DEFAULT_USER_AGENT)
        })
        .await
    }

    pub(crate) async fn post_json(
        &self,
        path: &str,
        body: &serde_json::Value,
    ) -> Result<String, RetryExhausted> {
        self.request_html(path, |client, url| {
            client.post(url).header(USER_AGENT, DEFAULT_USER_AGENT).json(body)
        })
        .await
    }

    pub(crate) async fn post_form_html(
        &self,
        path: &str,
        referer_path: &str,
        form_body: String,
    ) -> Result<String, RetryExhausted> {
        let origin = self.base_url.to_string();
        let referer = self.url(referer_path);

        self.request_html(path, |client, url| {
            client
                .post(url)
                .header(USER_AGENT, DEFAULT_USER_AGENT)
                .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
                .header(ORIGIN, origin.clone())
                .header(REFERER, referer.clone())
                .header("sec-fetch-mode", "cors")
                .header("sec-fetch-site", "same-origin")
                .header("x-requested-with", "XMLHttpRequest")
                .body(form_body.clone())
        })
        .await
    }

    async fn request_html(
        &self,
        path: &str,
        request: impl Fn(&Client, String) -> reqwest::RequestBuilder,
    ) -> Result<String, RetryExhausted> {
        let path = path.to_compact_string();
        let mut last_error = None;

        for attempt in 1..=self.attempts {
            self.limiter.until_ready().await;
            let result = request(&self.client, self.url(&path))
                .send()
                .await
                .and_then(successful_response);

            match result {
                Ok(response) => match response.text().await {
                    Ok(text) => return Ok(text),
                    Err(error) => {
                        debug!(%path, attempt, attempts = self.attempts, error = %error, "failed to read response body");
                        last_error = Some(error);
                    },
                },
                Err(error) => {
                    debug!(%path, attempt, attempts = self.attempts, error = %error, "request attempt failed");
                    last_error = Some(error);
                },
            }
        }

        Err(RetryExhausted {
            path,
            attempts: self.attempts,
            source: last_error.expect("at least one request attempt is always made"),
        })
    }
}

fn successful_response(response: Response) -> Result<Response, reqwest::Error> {
    if response.status().is_success() {
        Ok(response)
    } else {
        response.error_for_status()
    }
}

pub(crate) fn join_url(base_url: &str, path: &str) -> String {
    if path.starts_with("http://") || path.starts_with("https://") {
        return path.to_string();
    }

    format!(
        "{}/{}",
        base_url.trim_end_matches('/'),
        path.trim_start_matches('/')
    )
}

pub(crate) fn selector(value: &'static str) -> Selector {
    Selector::parse(value).expect("provider selector should be valid")
}

pub(crate) fn element_text(element: ElementRef<'_>) -> CompactString {
    element
        .text()
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .to_compact_string()
}

pub(crate) fn attr(element: ElementRef<'_>, name: &str) -> Option<CompactString> {
    element.value().attr(name).map(|value| value.to_compact_string())
}

pub(crate) fn extract_mal_id(url: &str) -> Option<AnimeId> {
    let marker = "myanimelist.net/anime/";
    let start = url.find(marker)? + marker.len();
    let digits: String = url[start..].chars().take_while(|c| c.is_ascii_digit()).collect();

    (!digits.is_empty()).then(|| digits.parse().ok()).flatten()
}

fn non_zero(value: u32) -> NonZeroU32 {
    NonZeroU32::new(value.max(1)).expect("value is clamped to be non-zero")
}

fn trim_trailing_slash(value: CompactString) -> CompactString {
    value.trim_end_matches('/').to_compact_string()
}
