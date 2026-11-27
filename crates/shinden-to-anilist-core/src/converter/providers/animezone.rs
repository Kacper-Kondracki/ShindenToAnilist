use std::{
    collections::HashSet,
    io,
};

use bon::Builder;
use futures_util::{
    Stream,
    StreamExt,
    stream::{
        self,
        BoxStream,
    },
};
use reqwest::Client;
use thiserror::Error;

pub use self::models::*;
use self::{
    detail_page::parse_detail_page,
    list_page::fetch_list,
};
use super::scraping::{
    RetryExhausted,
    ScrapeClient,
    ScrapeOptions,
};
use crate::converter::common::AnimeId;

mod detail_page;
mod list_page;
pub mod models;

const DEFAULT_BASE_URL: &str = "https://animezone.pl";

pub trait AnimeZoneListLoad {
    fn get_from_animezone(
        client: Client,
        username: impl Into<String> + Send,
    ) -> impl Future<Output = Result<AnimeZoneList, AnimeZoneError>> + Send;

    fn get_from_animezone_with_options(
        client: Client,
        username: impl Into<String> + Send,
        options: AnimeZoneFetchOptions,
    ) -> impl Future<Output = Result<AnimeZoneList, AnimeZoneError>> + Send;

    fn stream_from_animezone(client: Client, username: impl Into<String> + Send) -> AnimeZoneFetchStream;

    fn stream_from_animezone_with_options(
        client: Client,
        username: impl Into<String> + Send,
        options: AnimeZoneFetchOptions,
    ) -> AnimeZoneFetchStream;
}

#[derive(Builder, Debug, Clone)]
#[builder(start_fn = options)]
pub struct AnimeZoneFetchOptions {
    #[builder(default = DEFAULT_BASE_URL.to_string())]
    base_url: String,
    #[builder(default = 5)]
    requests_per_second: u32,
    #[builder(default = 5)]
    burst_size: u32,
    #[builder(default = 10)]
    max_concurrent_detail_requests: usize,
    #[builder(default = 2)]
    request_attempts: usize,
    #[builder(default = true)]
    fail_on_detail_error: bool,
}

impl Default for AnimeZoneFetchOptions {
    fn default() -> Self { Self::options().build() }
}

impl AnimeZoneFetchOptions {
    pub fn new() -> Self { Self::default() }

    pub fn base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }

    pub fn requests_per_second(mut self, requests_per_second: u32) -> Self {
        self.requests_per_second = requests_per_second;
        self
    }

    pub fn burst_size(mut self, burst_size: u32) -> Self {
        self.burst_size = burst_size;
        self
    }

    pub fn max_concurrent_detail_requests(mut self, max_concurrent_detail_requests: usize) -> Self {
        self.max_concurrent_detail_requests = max_concurrent_detail_requests.max(1);
        self
    }

    pub fn request_attempts(mut self, request_attempts: usize) -> Self {
        self.request_attempts = request_attempts.max(1);
        self
    }

    pub fn fail_on_detail_error(mut self, fail_on_detail_error: bool) -> Self {
        self.fail_on_detail_error = fail_on_detail_error;
        self
    }

    fn scrape_options(&self) -> ScrapeOptions {
        ScrapeOptions {
            requests_per_second: self.requests_per_second,
            burst_size: self.burst_size,
            max_concurrent_detail_requests: self.max_concurrent_detail_requests.max(1),
            request_attempts: self.request_attempts.max(1),
            fail_on_detail_error: self.fail_on_detail_error,
        }
    }
}

pub type AnimeZoneFetchStream = BoxStream<'static, Result<AnimeZoneFetchEvent, AnimeZoneError>>;

#[derive(Debug, Clone, PartialEq)]
pub enum AnimeZoneFetchEvent {
    Started {
        total_entries: usize,
    },
    Entry {
        current: usize,
        total_entries: usize,
        entry: AnimeZoneEntry,
    },
}

impl AnimeZoneFetchEvent {
    pub fn total_entries(&self) -> usize {
        match self {
            Self::Started { total_entries } | Self::Entry { total_entries, .. } => *total_entries,
        }
    }

    pub fn current(&self) -> usize {
        match self {
            Self::Started { .. } => 0,
            Self::Entry { current, .. } => *current,
        }
    }

    pub fn entry(&self) -> Option<&AnimeZoneEntry> {
        match self {
            Self::Started { .. } => None,
            Self::Entry { entry, .. } => Some(entry),
        }
    }
}

pub trait AnimeZoneFetchStreamExt:
    Stream<Item = Result<AnimeZoneFetchEvent, AnimeZoneError>> + Sized
{
    fn collect_animezone_list(self) -> impl Future<Output = Result<AnimeZoneList, AnimeZoneError>> + Send
    where
        Self: Send,
    {
        async move {
            let stream = self;
            futures_util::pin_mut!(stream);

            let mut entries = Vec::new();
            while let Some(event) = stream.next().await {
                if let AnimeZoneFetchEvent::Entry { entry, .. } = event? {
                    entries.push(entry);
                }
            }

            Ok(AnimeZoneList::from_entries(entries))
        }
    }
}

impl<T> AnimeZoneFetchStreamExt for T where
    T: Stream<Item = Result<AnimeZoneFetchEvent, AnimeZoneError>> + Sized
{
}

#[derive(Error, Debug)]
#[error(transparent)]
pub enum AnimeZoneError {
    Io(#[from] io::Error),
    Request(#[from] reqwest::Error),
    #[error("animezone request to {path} failed after {attempts} attempts")]
    RetryExhausted {
        path: String,
        attempts: usize,
        #[source]
        source: reqwest::Error,
    },
    #[error("AnimeZone profile list was not found")]
    ListNotFound,
    #[error("AnimeZone profile list changed during pagination")]
    ListChanged,
    #[error("AnimeZone profile list is private")]
    PrivateList,
    #[error("animezone parse error at {path}: {message}")]
    Parse {
        path: String,
        message: String,
    },
}

impl From<RetryExhausted> for AnimeZoneError {
    fn from(error: RetryExhausted) -> Self {
        Self::RetryExhausted {
            path: error.path.into(),
            attempts: error.attempts,
            source: error.source,
        }
    }
}

impl AnimeZoneListLoad for AnimeZoneList {
    async fn get_from_animezone(
        client: Client,
        username: impl Into<String> + Send,
    ) -> Result<AnimeZoneList, AnimeZoneError> {
        Self::get_from_animezone_with_options(client, username, AnimeZoneFetchOptions::default()).await
    }

    async fn get_from_animezone_with_options(
        client: Client,
        username: impl Into<String> + Send,
        options: AnimeZoneFetchOptions,
    ) -> Result<AnimeZoneList, AnimeZoneError> {
        Self::stream_from_animezone_with_options(client, username, options)
            .collect_animezone_list()
            .await
    }

    fn stream_from_animezone(client: Client, username: impl Into<String> + Send) -> AnimeZoneFetchStream {
        Self::stream_from_animezone_with_options(client, username, AnimeZoneFetchOptions::default())
    }

    fn stream_from_animezone_with_options(
        client: Client,
        username: impl Into<String> + Send,
        options: AnimeZoneFetchOptions,
    ) -> AnimeZoneFetchStream {
        Self::stream_with_detail_filter(client, username.into(), options, |entries| async move {
            entries.into_iter().map(|entry| entry.id()).collect()
        })
    }
}

impl AnimeZoneList {
    pub fn stream_with_detail_filter<F>(
        client: Client,
        username: String,
        options: AnimeZoneFetchOptions,
        select_details: impl FnOnce(Vec<AnimeZoneEntry>) -> F + Send + 'static,
    ) -> AnimeZoneFetchStream
    where
        F: Future<Output = HashSet<AnimeId>> + Send + 'static,
    {
        let scrape = options.scrape_options();
        let client = ScrapeClient::new(client, options.base_url, scrape);

        stream::once(async move {
            let items = fetch_list(&client, &username).await?;
            let base_entries = items
                .iter()
                .cloned()
                .map(|item| AnimeZoneEntry::from_scraped(item, None))
                .collect();
            let detail_ids = select_details(base_entries).await;
            Ok((client, items, detail_ids))
        })
        .flat_map(move |result: Result<_, AnimeZoneError>| -> AnimeZoneFetchStream {
            let (client, items, detail_ids) = match result {
                Ok(value) => value,
                Err(error) => return stream::once(async move { Err(error) }).boxed(),
            };
            let total_entries = items.len();
            let started = stream::once(async move { Ok(AnimeZoneFetchEvent::Started { total_entries }) });
            let entries = stream::iter(items)
                .map(move |item| {
                    let client = client.clone();
                    let lookup = detail_ids.contains(&models::animezone_id(&item.slug));
                    async move { fetch_entry(&client, item, lookup, scrape.fail_on_detail_error).await }
                })
                .buffer_unordered(scrape.max_concurrent_detail_requests)
                .enumerate()
                .map(move |(index, entry)| {
                    entry.map(|entry| AnimeZoneFetchEvent::Entry {
                        current: index + 1,
                        total_entries,
                        entry,
                    })
                });
            started.chain(entries).boxed()
        })
        .boxed()
    }
}

async fn fetch_entry(
    client: &ScrapeClient,
    item: AnimeZoneListItem,
    lookup: bool,
    fail_on_detail_error: bool,
) -> Result<AnimeZoneEntry, AnimeZoneError> {
    if !lookup {
        return Ok(AnimeZoneEntry::from_scraped(item, None));
    }

    let path = format!("/pl/series/{}", item.slug);
    let result = match client.get_html(&path).await {
        Ok(html) => parse_detail_page(&path, &html),
        Err(error) => Err(error.into()),
    };
    let detail = match result {
        Ok(detail) => Some(detail),
        Err(error) if fail_on_detail_error => return Err(error),
        Err(error) => {
            tracing::debug!(%error, %path, "AnimeZone details unavailable");
            None
        },
    };
    Ok(AnimeZoneEntry::from_scraped(item, detail))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::converter::exporter::WatchStatus;

    #[tokio::test]
    async fn detail_lookup_is_selective_and_can_fail_without_losing_the_entry() {
        let client = ScrapeClient::new(
            Client::new(),
            "http://[",
            ScrapeOptions {
                request_attempts: 1,
                ..ScrapeOptions::default()
            },
        );
        let item = AnimeZoneListItem {
            title: "Example".into(),
            slug: "example".into(),
            watch_status: WatchStatus::Watching,
            watched_episodes: 3,
            raw_watch_status: None,
            alternative_title: None,
            anime_type: None,
            episodes: Some(12),
            score: Some(8),
        };

        let skipped = fetch_entry(&client, item.clone(), false, true).await.unwrap();
        let required_detail = fetch_entry(&client, item.clone(), true, true).await;
        assert!(matches!(
            required_detail,
            Err(AnimeZoneError::RetryExhausted { .. })
        ));
        let optional_detail = fetch_entry(&client, item, true, false).await.unwrap();
        assert_eq!(skipped, optional_detail);
        assert_eq!(optional_detail.score(), Some(8));
    }
}
