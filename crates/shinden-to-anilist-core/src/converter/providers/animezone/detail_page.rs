use scraper::Html;
use serde::Deserialize;

use super::{
    AnimeZoneDetail,
    AnimeZoneError,
};
use crate::converter::providers::scraping::{
    extract_mal_id,
    selector,
};

#[derive(Deserialize)]
struct StructuredData {
    #[serde(rename = "@graph")]
    graph: Vec<SeriesMetadata>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SeriesMetadata {
    #[serde(rename = "@id")]
    id: Option<String>,
    #[serde(default)]
    same_as: Vec<String>,
    date_published: Option<String>,
    number_of_episodes: Option<i32>,
}

pub(super) fn parse_detail_page(path: &str, html: &str) -> Result<AnimeZoneDetail, AnimeZoneError> {
    let document = Html::parse_document(html);
    let scripts = selector("script[type=\"application/ld+json\"]");
    let entity_id = format!("{path}#entity");
    let series = document
        .select(&scripts)
        .filter_map(|script| serde_json::from_str::<StructuredData>(&script.text().collect::<String>()).ok())
        .flat_map(|data| data.graph)
        .find(|entry| entry.id.as_deref().is_some_and(|id| id.ends_with(&entity_id)))
        .ok_or_else(|| AnimeZoneError::Parse {
            path: path.to_string(),
            message: "anime series metadata is missing".to_string(),
        })?;

    let mal_id = series.same_as.iter().find_map(|link| {
        let url = reqwest::Url::parse(link).ok()?;
        matches!(url.host_str(), Some("myanimelist.net" | "www.myanimelist.net"))
            .then(|| extract_mal_id(link))
            .flatten()
    });
    let year = series
        .date_published
        .and_then(|date| date.split('-').next()?.parse().ok());

    Ok(AnimeZoneDetail {
        mal_id,
        year,
        episodes: series.number_of_episodes,
        ..AnimeZoneDetail::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_mal_link_and_release_year_from_the_requested_series() {
        let html = r#"<script type="application/ld+json">{"@graph":[
            {"@id":"https://animezone.pl/pl/series/example#webpage"},
            {"@id":"https://animezone.pl/pl/series/example#entity","numberOfEpisodes":26,
             "datePublished":"2026-07-02T17:26:00+00:00",
             "sameAs":["https://myanimelist.net/anime/59741/Example"]}
        ]}</script>"#;
        let detail = parse_detail_page("/pl/series/example", html).unwrap();
        assert_eq!(detail.mal_id, Some(59741));
        assert_eq!(detail.year, Some(2026));
        assert_eq!(detail.episodes, Some(26));
    }
}
