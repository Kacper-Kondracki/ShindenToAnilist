use chrono::NaiveDate;
use compact_str::CompactString;
use indexmap::IndexMap;
use rayon::prelude::*;
use serde::Deserialize;

use crate::{
    converter::{
        common::AnimeId,
        database,
        exporter,
        extractor::title_processor,
        providers::shinden::models,
    },
    utils::*,
};

#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub(super) struct AnimeEntry {
    title_id: AnimeId,
    watch_status: Option<CompactString>,
    #[serde(deserialize_with = "de_bool_from_num")]
    is_favourite: bool,
    title: CompactString,
    cover_id: Option<i32>,
    #[serde(default, deserialize_with = "de_timestamp")]
    premiere_date: Option<NaiveDate>,
    #[serde(default, deserialize_with = "de_timestamp")]
    finish_date: Option<NaiveDate>,
    title_status: TitleStatus,
    episodes: Option<i32>,
    anime_type: Option<AnimeType>,
    title_type: Option<AnimeType>,
    #[serde(deserialize_with = "de_from_string")]
    watched_episodes_cnt: i32,
    rate_total: Option<i32>,
    user_note: Option<CompactString>,
    description_pl: Option<CompactString>,
}

impl AnimeEntry {
    pub(super) fn into_model(self) -> models::AnimeEntry {
        let metadata = title_processor::process(&self.title);
        let normalized_title = normalize_str(&self.title);
        let watch_status = parse_watch_status(self.watch_status.as_deref());
        let raw_watch_status = self
            .watch_status
            .filter(|status| watch_status == exporter::WatchStatus::Unknown && !status.trim().is_empty());
        models::AnimeEntry {
            id: self.title_id,
            cover_id: self.cover_id,
            title: self.title,
            normalized_title,
            metadata,
            anime_status: self.title_status.to_model(),
            anime_type: self
                .anime_type
                .filter(|kind| *kind != AnimeType::Unknown)
                .or(self.title_type)
                .unwrap_or(AnimeType::Unknown)
                .to_model(),
            premiere_date: self.premiere_date,
            finish_date: self.finish_date,
            episodes: self.episodes,
            is_favourite: self.is_favourite,
            watch_status,
            raw_watch_status,
            watched_episodes: self.watched_episodes_cnt,
            score: self.rate_total,
            note: self.user_note,
            description: self.description_pl,
        }
    }
}

#[derive(Deserialize, Copy, Clone, Debug, Eq, PartialEq)]
pub(super) enum AnimeType {
    Music,
    #[serde(rename = "OVA")]
    Ova,
    Special,
    #[serde(rename = "TV")]
    Tv,
    #[serde(rename = "ONA")]
    Ona,
    Movie,
    #[serde(other)]
    Unknown,
}

impl AnimeType {
    pub(super) fn to_model(self) -> database::AnimeType {
        match self {
            AnimeType::Music => database::AnimeType::Ova,
            AnimeType::Ova => database::AnimeType::Ova,
            AnimeType::Special => database::AnimeType::Special,
            AnimeType::Tv => database::AnimeType::Tv,
            AnimeType::Ona => database::AnimeType::Ona,
            AnimeType::Movie => database::AnimeType::Movie,
            AnimeType::Unknown => database::AnimeType::Unknown,
        }
    }
}

#[derive(Deserialize, Copy, Clone, Debug, Eq, PartialEq)]
pub(super) enum TitleStatus {
    #[serde(rename = "Finished Airing")]
    FinishedAiring,
    #[serde(rename = "Currently Airing")]
    CurrentlyAiring,
    #[serde(rename = "Proposal")]
    Proposal,
    #[serde(rename = "Not yet aired")]
    NotYetAired,
}

impl TitleStatus {
    pub(super) fn to_model(self) -> database::AnimeStatus {
        match self {
            TitleStatus::FinishedAiring => database::AnimeStatus::Finished,
            TitleStatus::CurrentlyAiring => database::AnimeStatus::Ongoing,
            TitleStatus::Proposal => database::AnimeStatus::Upcoming,
            TitleStatus::NotYetAired => database::AnimeStatus::Upcoming,
        }
    }
}

fn parse_watch_status(value: Option<&str>) -> exporter::WatchStatus {
    use exporter::WatchStatus;
    match value.map(str::trim) {
        Some("completed") => WatchStatus::Completed,
        Some("plan") => WatchStatus::PlanToWatch,
        Some("in progress") => WatchStatus::Watching,
        Some("skip" | "dropped") => WatchStatus::Dropped,
        Some("hold") => WatchStatus::OnHold,
        _ => WatchStatus::Unknown,
    }
}

#[derive(Deserialize, Debug, Clone)]
pub(super) struct AnimeList {
    // count: usize,
    items: Vec<AnimeEntry>,
}

impl AnimeList {
    fn sort(map: &mut IndexMap<AnimeId, models::AnimeEntry>) { map.sort_unstable_keys() }
    #[allow(unused)]
    pub(super) fn into_map(self) -> IndexMap<AnimeId, models::AnimeEntry> {
        let mut map = self
            .items
            .into_iter()
            .map(|a| {
                let a = a.into_model();
                (a.id, a)
            })
            .collect();
        Self::sort(&mut map);
        map
    }
    pub(super) fn par_into_map(self) -> IndexMap<AnimeId, models::AnimeEntry> {
        let mut map = self
            .items
            .into_par_iter()
            .map(|a| {
                let a = a.into_model();
                (a.id, a)
            })
            .collect();
        Self::sort(&mut map);
        map
    }
}

#[derive(Deserialize, Debug, Clone)]
pub(super) struct Response {
    #[serde(deserialize_with = "de_bool_from_num")]
    success: bool,
    message: String,
    result: Option<AnimeList>,
}

impl Response {
    #[allow(unused)]
    pub(super) fn try_into_model(self) -> Result<models::ShindenList, String> {
        if !self.success {
            return Err(self.message);
        }
        let result = self.result.ok_or(self.message)?;
        let entries = result.into_map();
        Ok(models::ShindenList { entries })
    }
    pub(super) fn try_par_into_model(self) -> Result<models::ShindenList, String> {
        if !self.success {
            return Err(self.message);
        }
        let result = self.result.ok_or(self.message)?;
        let entries = result.par_into_map();
        Ok(models::ShindenList { entries })
    }
}

#[cfg(test)]
mod tests {
    use crate::converter::{
        common::AnimeList,
        exporter::WatchStatus,
        providers::shinden::{
            ShindenList,
            ShindenListLoad,
        },
    };

    #[test]
    fn unfamiliar_watch_status_does_not_reject_the_list() {
        let payload = r#"{"success":1,"message":"","result":{"items":[{
            "titleId":123,"title":"Example","watchStatus":"revisiting","isFavourite":0,
            "premiereDate":null,"finishDate":null,"titleStatus":"Finished Airing",
            "episodes":12,"animeType":"TV","watchedEpisodesCnt":"3","rateTotal":8
        }]}}"#;
        let list = ShindenList::from_reader(&mut payload.as_bytes()).unwrap();
        let entry = list.get_unwrap(123);
        assert_eq!(entry.watch_status(), WatchStatus::Unknown);
        assert_eq!(entry.raw_watch_status(), Some("revisiting"));
        assert_eq!(entry.watched_episodes(), 3);
        assert_eq!(entry.score(), Some(8));

        use crate::converter::exporter::xml::{
            XmlExportError,
            XmlExporter,
        };
        let mut xml = Vec::new();
        let result =
            XmlExporter::default().export_with_statuses(&list, [(123, 456, None)].into_iter(), &mut xml);
        assert!(matches!(result, Err(XmlExportError::UnresolvedWatchStatus(123))));
        assert!(xml.is_empty());

        XmlExporter::default()
            .export_with_statuses(
                &list,
                [(123, 456, Some(WatchStatus::OnHold))].into_iter(),
                &mut xml,
            )
            .unwrap();
        let xml = String::from_utf8(xml).unwrap();
        assert!(xml.contains("<my_status>On-Hold</my_status>"));
        assert!(xml.contains("<my_score>8</my_score>"));
        assert!(xml.contains("<my_watched_episodes>3</my_watched_episodes>"));
    }
}
