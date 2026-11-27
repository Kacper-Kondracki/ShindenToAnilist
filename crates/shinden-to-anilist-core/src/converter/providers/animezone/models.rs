use ambassador::Delegate;
use chrono::NaiveDate;
use compact_str::CompactString;
use indexmap::IndexMap;
use rayon::prelude::*;
use serde::{
    Deserialize,
    Serialize,
};
use sha2::{
    Digest,
    Sha256,
};

use crate::{
    converter::{
        common::{
            AnimeId,
            AnimeList,
            ExportView,
            MatchView,
            ambassador_impl_AnimeList,
        },
        database::{
            AnimeStatus,
            AnimeType,
        },
        exporter::WatchStatus,
        extractor::{
            TitleMetadata,
            title_processor,
        },
    },
    utils::normalize_str,
};

#[derive(Serialize, Deserialize, Debug, Clone, Delegate, PartialEq)]
#[delegate(AnimeList, target = "entries")]
pub struct AnimeZoneList {
    pub(super) entries: IndexMap<AnimeId, AnimeZoneEntry>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct AnimeZoneEntry {
    pub(super) id: AnimeId,
    pub(super) slug: CompactString,
    pub(super) title: CompactString,
    pub(super) normalized_title: CompactString,
    pub(super) metadata: TitleMetadata,
    pub(super) alternative_title: Option<CompactString>,
    pub(super) mal_id: Option<AnimeId>,
    pub(super) anime_status: Option<AnimeStatus>,
    pub(super) anime_type: Option<AnimeType>,
    pub(super) year: Option<i32>,
    pub(super) episodes: Option<i32>,
    pub(super) watch_status: WatchStatus,
    pub(super) watched_episodes: i32,
    pub(super) raw_watch_status: Option<CompactString>,
    pub(super) score: Option<i32>,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct AnimeZoneListItem {
    pub(super) watch_status: WatchStatus,
    pub(super) watched_episodes: i32,
    pub(super) raw_watch_status: Option<CompactString>,
    pub(super) alternative_title: Option<CompactString>,
    pub(super) anime_type: Option<AnimeType>,
    pub(super) episodes: Option<i32>,
    pub(super) slug: CompactString,
    pub(super) title: CompactString,
    pub(super) score: Option<i32>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct AnimeZoneDetail {
    pub(super) mal_id: Option<AnimeId>,
    pub(super) alternative_title: Option<CompactString>,
    pub(super) anime_status: Option<AnimeStatus>,
    pub(super) anime_type: Option<AnimeType>,
    pub(super) year: Option<i32>,
    pub(super) episodes: Option<i32>,
}

impl AnimeZoneList {
    pub fn from_entries(entries: impl IntoIterator<Item = AnimeZoneEntry>) -> Self {
        let mut map = IndexMap::new();

        for entry in entries {
            map.entry(entry.id).or_insert(entry);
        }

        map.sort_unstable_keys();
        Self { entries: map }
    }

    pub fn direct_mal_matches(&self) -> impl Iterator<Item = (AnimeId, AnimeId)> + '_ {
        self.entries
            .iter()
            .filter_map(|(&id, entry)| entry.mal_id.map(|mal_id| (id, mal_id)))
    }

    pub fn entries_without_mal_id(&self) -> impl Iterator<Item = &AnimeZoneEntry> {
        self.entries.values().filter(|entry| entry.mal_id.is_none())
    }

    pub fn missing_mal_id_count(&self) -> usize { self.entries_without_mal_id().count() }
}

impl AnimeZoneEntry {
    pub fn id(&self) -> AnimeId { self.id }
    pub fn slug(&self) -> &str { &self.slug }
    pub fn title(&self) -> &str { &self.title }
    pub fn alternative_title(&self) -> Option<&str> { self.alternative_title.as_deref() }
    pub fn mal_id(&self) -> Option<AnimeId> { self.mal_id }
    pub fn anime_status(&self) -> Option<AnimeStatus> { self.anime_status }
    pub fn anime_type(&self) -> Option<AnimeType> { self.anime_type }
    pub fn year(&self) -> Option<i32> { self.year }
    pub fn episodes(&self) -> Option<i32> { self.episodes }
    pub fn watch_status(&self) -> WatchStatus { self.watch_status }
    pub fn raw_watch_status(&self) -> Option<&str> { self.raw_watch_status.as_deref() }
    pub fn score(&self) -> Option<i32> { self.score }

    pub(super) fn from_scraped(item: AnimeZoneListItem, detail: Option<AnimeZoneDetail>) -> Self {
        let detail = detail.unwrap_or_default();
        let metadata = title_processor::process(&item.title);
        let normalized_title = normalize_str(&item.title);

        Self {
            id: animezone_id(&item.slug),
            slug: item.slug,
            title: item.title,
            normalized_title,
            metadata,
            alternative_title: item.alternative_title.or(detail.alternative_title),
            mal_id: detail.mal_id,
            anime_status: detail.anime_status,
            anime_type: item.anime_type.or(detail.anime_type),
            year: detail.year,
            episodes: item.episodes.or(detail.episodes),
            watch_status: item.watch_status,
            watched_episodes: item.watched_episodes,
            raw_watch_status: item.raw_watch_status,
            score: item.score,
        }
    }
}

impl MatchView for AnimeZoneEntry {
    fn title(&self) -> &str { &self.title }
    fn normalized_title(&self) -> &str { &self.normalized_title }
    fn title_metadata(&self) -> Option<&TitleMetadata> { Some(&self.metadata) }
    fn year(&self) -> Option<Option<i32>> { Some(self.year) }
    fn anime_type(&self) -> Option<AnimeType> { self.anime_type }
    fn status(&self) -> Option<AnimeStatus> { self.anime_status }
    fn episodes(&self) -> Option<i32> { self.episodes }
}

impl ExportView for AnimeZoneEntry {
    fn watched_episodes(&self) -> i32 { self.watched_episodes }

    fn start_date(&self) -> Option<NaiveDate> { None }
    fn finish_date(&self) -> Option<NaiveDate> { None }
    fn score(&self) -> i32 { self.score.unwrap_or_default() }
    fn status(&self) -> WatchStatus { self.watch_status }
}

pub(super) fn animezone_id(slug: &str) -> AnimeId {
    let digest = Sha256::digest(slug.as_bytes());
    AnimeId::from_be_bytes(
        digest[..8]
            .try_into()
            .expect("sha256 digest always has at least eight bytes"),
    )
}
