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
use tracing::debug;

pub use self::models::*;
use self::{
    detail_page::{
        parse_detail_page,
        parse_tooltip_page,
    },
    list_page::parse_list_page,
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

const DEFAULT_BASE_URL: &str = "https://ogladajanime.pl";
const TOOLTIP_PATH: &str = "/manager.php?action=get_anime_tooltip";

pub trait OgladajAnimeListLoad {
    fn get_from_ogladajanime(
        client: Client,
        user_id: impl Into<String> + Send,
    ) -> impl Future<Output = Result<OgladajAnimeList, OgladajAnimeError>> + Send;

    fn get_from_ogladajanime_with_options(
        client: Client,
        user_id: impl Into<String> + Send,
        options: OgladajAnimeFetchOptions,
    ) -> impl Future<Output = Result<OgladajAnimeList, OgladajAnimeError>> + Send;

    fn stream_from_ogladajanime(client: Client, user_id: impl Into<String> + Send)
    -> OgladajAnimeFetchStream;

    fn stream_from_ogladajanime_with_options(
        client: Client,
        user_id: impl Into<String> + Send,
        options: OgladajAnimeFetchOptions,
    ) -> OgladajAnimeFetchStream;
}

#[derive(Builder, Debug, Clone)]
#[builder(start_fn = options)]
pub struct OgladajAnimeFetchOptions {
    #[builder(default = DEFAULT_BASE_URL.to_string())]
    base_url: String,
    #[builder(default = 3)]
    requests_per_second: u32,
    #[builder(default = 1)]
    burst_size: u32,
    #[builder(default = 1)]
    max_concurrent_detail_requests: usize,
    #[builder(default = 2)]
    request_attempts: usize,
    #[builder(default = true)]
    fail_on_detail_error: bool,
}

impl Default for OgladajAnimeFetchOptions {
    fn default() -> Self { Self::options().build() }
}

impl OgladajAnimeFetchOptions {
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

pub type OgladajAnimeFetchStream = BoxStream<'static, Result<OgladajAnimeFetchEvent, OgladajAnimeError>>;

#[derive(Debug, Clone, PartialEq)]
pub enum OgladajAnimeFetchEvent {
    Started {
        total_entries: usize,
    },
    Entry {
        current: usize,
        total_entries: usize,
        entry: OgladajAnimeEntry,
    },
}

impl OgladajAnimeFetchEvent {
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

    pub fn entry(&self) -> Option<&OgladajAnimeEntry> {
        match self {
            Self::Started { .. } => None,
            Self::Entry { entry, .. } => Some(entry),
        }
    }
}

pub trait OgladajAnimeFetchStreamExt:
    Stream<Item = Result<OgladajAnimeFetchEvent, OgladajAnimeError>> + Sized
{
    fn collect_ogladajanime_list(
        self,
    ) -> impl Future<Output = Result<OgladajAnimeList, OgladajAnimeError>> + Send
    where
        Self: Send,
    {
        async move {
            let stream = self;
            futures_util::pin_mut!(stream);

            let mut entries = Vec::new();
            while let Some(event) = stream.next().await {
                if let OgladajAnimeFetchEvent::Entry { entry, .. } = event? {
                    entries.push(entry);
                }
            }

            Ok(OgladajAnimeList::from_entries(entries))
        }
    }
}

impl<T> OgladajAnimeFetchStreamExt for T where
    T: Stream<Item = Result<OgladajAnimeFetchEvent, OgladajAnimeError>> + Sized
{
}

#[derive(Error, Debug)]
#[error(transparent)]
pub enum OgladajAnimeError {
    Io(#[from] io::Error),
    Request(#[from] reqwest::Error),
    #[error("ogladajanime request to {path} failed after {attempts} attempts")]
    RetryExhausted {
        path: String,
        attempts: usize,
        #[source]
        source: reqwest::Error,
    },
    #[error("Oglądaj Anime list at {path} is private")]
    PrivateList {
        path: String,
    },
    #[error("ogladajanime parse error at {path}: {message}")]
    Parse {
        path: String,
        message: String,
    },
}

impl From<RetryExhausted> for OgladajAnimeError {
    fn from(error: RetryExhausted) -> Self {
        Self::RetryExhausted {
            path: error.path.into(),
            attempts: error.attempts,
            source: error.source,
        }
    }
}

fn fetch_ogladajanime_details(
    client: ScrapeClient,
    user_id: String,
    items: Vec<OgladajAnimeListItem>,
    options: ScrapeOptions,
    detail_ids: HashSet<AnimeId>,
) -> impl Stream<Item = Result<(OgladajAnimeListItem, Option<OgladajAnimeDetail>), OgladajAnimeError>> + Send
{
    stream::iter(items.into_iter().map(move |item| {
        let client = client.clone();
        let user_id = user_id.clone();

        // Detail episode totals also constrain exported progress for decisive matches.
        let lookup = item.watched_episodes > 0 || detail_ids.contains(&item.id);
        async move {
            if lookup {
                fetch_ogladajanime_detail(client, user_id, item, options).await
            } else {
                Ok((item, None))
            }
        }
    }))
    .buffer_unordered(options.max_concurrent_detail_requests)
}

async fn fetch_ogladajanime_detail(
    client: ScrapeClient,
    user_id: String,
    item: OgladajAnimeListItem,
    options: ScrapeOptions,
) -> Result<(OgladajAnimeListItem, Option<OgladajAnimeDetail>), OgladajAnimeError> {
    let path = format!("/anime/{}", item.slug);

    match client.get_html(&path).await {
        Ok(html) => match parse_detail_page(&path, &html) {
            Ok(detail) => Ok((item, Some(detail))),
            Err(error) => match fetch_tooltip_detail(&client, &user_id, item.id).await {
                Ok(detail) => {
                    debug!(
                        %path,
                        anime_id = item.id,
                        error = %error,
                        "ogladajanime detail page parse failed; tooltip fallback succeeded"
                    );
                    Ok((item, Some(detail)))
                },
                Err(tooltip_error) if options.fail_on_detail_error => {
                    debug!(
                        %path,
                        anime_id = item.id,
                        error = %error,
                        tooltip_error = %tooltip_error,
                        "ogladajanime detail page parse failed and tooltip fallback failed"
                    );
                    Err(error)
                },
                Err(tooltip_error) => {
                    debug!(
                        %path,
                        anime_id = item.id,
                        error = %error,
                        tooltip_error = %tooltip_error,
                        "ogladajanime detail page parse failed and tooltip fallback failed; continuing without detail"
                    );
                    Ok((item, None))
                },
            },
        },
        Err(error) => match fetch_tooltip_detail(&client, &user_id, item.id).await {
            Ok(detail) => {
                debug!(
                    %path,
                    anime_id = item.id,
                    error = %error,
                    "ogladajanime detail page request failed; tooltip fallback succeeded"
                );
                Ok((item, Some(detail)))
            },
            Err(tooltip_error) if options.fail_on_detail_error => {
                debug!(
                    %path,
                    anime_id = item.id,
                    error = %error,
                    tooltip_error = %tooltip_error,
                    "ogladajanime detail page request failed and tooltip fallback failed"
                );
                Err(error.into())
            },
            Err(tooltip_error) => {
                debug!(
                    %path,
                    anime_id = item.id,
                    error = %error,
                    tooltip_error = %tooltip_error,
                    "ogladajanime detail page request failed and tooltip fallback failed; continuing without detail"
                );
                Ok((item, None))
            },
        },
    }
}

async fn fetch_tooltip_detail(
    client: &ScrapeClient,
    user_id: &str,
    anime_id: AnimeId,
) -> Result<OgladajAnimeDetail, OgladajAnimeError> {
    let referer = format!("/anime_list/{user_id}");
    let form = format!("id={anime_id}");
    let html = client.post_form_html(TOOLTIP_PATH, &referer, form).await?;

    parse_tooltip_page(TOOLTIP_PATH, &html)
        .inspect_err(|error| debug!(anime_id, error = %error, "ogladajanime tooltip parse failed"))
}

impl OgladajAnimeListLoad for OgladajAnimeList {
    async fn get_from_ogladajanime(
        client: Client,
        user_id: impl Into<String> + Send,
    ) -> Result<OgladajAnimeList, OgladajAnimeError> {
        Self::get_from_ogladajanime_with_options(client, user_id, OgladajAnimeFetchOptions::default()).await
    }

    async fn get_from_ogladajanime_with_options(
        client: Client,
        user_id: impl Into<String> + Send,
        options: OgladajAnimeFetchOptions,
    ) -> Result<OgladajAnimeList, OgladajAnimeError> {
        Self::stream_from_ogladajanime_with_options(client, user_id, options)
            .collect_ogladajanime_list()
            .await
    }

    fn stream_from_ogladajanime(
        client: Client,
        user_id: impl Into<String> + Send,
    ) -> OgladajAnimeFetchStream {
        Self::stream_from_ogladajanime_with_options(client, user_id, OgladajAnimeFetchOptions::default())
    }

    fn stream_from_ogladajanime_with_options(
        client: Client,
        user_id: impl Into<String> + Send,
        options: OgladajAnimeFetchOptions,
    ) -> OgladajAnimeFetchStream {
        Self::stream_with_detail_filter(client, user_id.into(), options, |entries| async move {
            entries.into_iter().map(|entry| entry.id()).collect()
        })
    }
}

impl OgladajAnimeList {
    pub fn stream_with_detail_filter<F>(
        client: Client,
        user_id: String,
        options: OgladajAnimeFetchOptions,
        select_details: impl FnOnce(Vec<OgladajAnimeEntry>) -> F + Send + 'static,
    ) -> OgladajAnimeFetchStream
    where
        F: Future<Output = HashSet<AnimeId>> + Send + 'static,
    {
        let scrape = options.scrape_options();
        let scrape_client = ScrapeClient::new(client, options.base_url, scrape);
        let list_user_id = user_id.clone();

        stream::once(async move {
            let path = format!("/anime_list/{list_user_id}");
            let html = scrape_client.get_html(&path).await?;
            let (mut items, _) = parse_list_page(&path, &html)?;
            let mut seen = HashSet::new();
            items.retain(|item| seen.insert(item.id));
            let base_entries = items
                .iter()
                .cloned()
                .map(|item| OgladajAnimeEntry::from_scraped(item, None))
                .collect();
            let detail_ids = select_details(base_entries).await;
            Ok((scrape_client, items, detail_ids))
        })
        .flat_map(
            move |result: Result<_, OgladajAnimeError>| -> OgladajAnimeFetchStream {
                match result {
                    Ok((scrape_client, items, detail_ids)) => {
                        let total_entries = items.len();
                        let started =
                            stream::once(
                                async move { Ok(OgladajAnimeFetchEvent::Started { total_entries }) },
                            );
                        let entries = fetch_ogladajanime_details(
                            scrape_client,
                            user_id.clone(),
                            items,
                            scrape,
                            detail_ids,
                        )
                        .enumerate()
                        .map(move |(index, result)| {
                            result.map(|(item, detail)| OgladajAnimeFetchEvent::Entry {
                                current: index + 1,
                                total_entries,
                                entry: OgladajAnimeEntry::from_scraped(item, detail),
                            })
                        });

                        started.chain(entries).boxed()
                    },
                    Err(error) => stream::once(async move { Err(error) }).boxed(),
                }
            },
        )
        .boxed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::converter::exporter::WatchStatus;

    #[tokio::test]
    async fn keeps_detail_lookup_for_watched_progress_without_a_selected_match() {
        let options = ScrapeOptions {
            request_attempts: 1,
            ..ScrapeOptions::default()
        };
        let client = ScrapeClient::new(Client::new(), "http://[", options);
        let item = OgladajAnimeListItem {
            id: 12913,
            slug: "douluo-dalu-2nd-season".into(),
            title: "Douluo Dalu 2nd Season".into(),
            anime_type: None,
            watch_status: WatchStatus::Completed,
            raw_watch_status: None,
            watched_episodes: 238,
            total_episodes: Some(238),
            score: Some(8),
        };
        let unwatched = OgladajAnimeListItem {
            id: 2,
            watched_episodes: 0,
            ..item.clone()
        };
        let results = fetch_ogladajanime_details(
            client,
            "123".to_string(),
            vec![item, unwatched],
            options,
            HashSet::new(),
        )
        .collect::<Vec<_>>()
        .await;
        assert!(results.iter().any(|result| result.is_err()));
        assert!(
            results
                .iter()
                .any(|result| matches!(result, Ok((item, None)) if item.id == 2))
        );
    }
}
