use compact_str::{
    CompactString,
    ToCompactString,
};
use scraper::Html;

use super::{
    OgladajAnimeError,
    models::OgladajAnimeListItem,
};
use crate::converter::{
    common::AnimeId,
    database::AnimeType,
    exporter::WatchStatus,
    providers::scraping::{
        attr,
        element_text,
        selector,
    },
};

pub(super) fn parse_list_page(
    path: &str,
    html: &str,
) -> Result<(Vec<OgladajAnimeListItem>, usize), OgladajAnimeError> {
    let document = Html::parse_document(html);
    reject_private_list(path, &document)?;

    let list_selector = selector("table#my_anime_table > tbody");
    if document.select(&list_selector).next().is_none() {
        return Err(OgladajAnimeError::Parse {
            path: path.to_string(),
            message: "anime list table or table body is missing".to_string(),
        });
    }

    let row_selector = selector("table#my_anime_table > tbody > tr");
    let cell_selector = selector("td");
    let title_selector = selector("a[href^=\"/anime/\"]");

    let items = document
        .select(&row_selector)
        .filter(|row| {
            // Empty lists can show a placeholder that spans all columns.
            row.value()
                .id()
                .is_some_and(|id| id.starts_with("anime_list_item_"))
                || row.select(&cell_selector).nth(1).is_some()
        })
        .map(|row| {
            let cells = row.select(&cell_selector).collect::<Vec<_>>();
            if cells.len() < 7 {
                return Err(OgladajAnimeError::Parse {
                    path: path.to_string(),
                    message: "anime list row has fewer than seven cells".to_string(),
                });
            }

            let row_id = attr(row, "id").ok_or_else(|| OgladajAnimeError::Parse {
                path: path.to_string(),
                message: "anime list row is missing id".to_string(),
            })?;
            let id = parse_row_id(&row_id).ok_or_else(|| OgladajAnimeError::Parse {
                path: path.to_string(),
                message: format!("anime list row id is not recognized: {row_id}"),
            })?;
            let title_link =
                cells[2]
                    .select(&title_selector)
                    .next()
                    .ok_or_else(|| OgladajAnimeError::Parse {
                        path: path.to_string(),
                        message: "anime list row is missing title link".to_string(),
                    })?;
            let href = attr(title_link, "href").ok_or_else(|| OgladajAnimeError::Parse {
                path: path.to_string(),
                message: "anime list title link is missing href".to_string(),
            })?;
            let slug = anime_slug(&href).ok_or_else(|| OgladajAnimeError::Parse {
                path: path.to_string(),
                message: format!("anime href is not an OgladajAnime anime path: {href}"),
            })?;
            let title = element_text(title_link);
            let status = element_text(cells[3]);
            let score = element_text(cells[4]);
            let progress = element_text(cells[5]);
            let anime_type = element_text(cells[6]);
            let (watched_episodes, total_episodes) = parse_progress(&progress);

            let watch_status = parse_watch_status(&status);
            Ok(OgladajAnimeListItem {
                id,
                slug,
                title,
                anime_type: parse_type(&anime_type),
                watch_status,
                raw_watch_status: (watch_status == WatchStatus::Unknown && !status.is_empty())
                    .then_some(status),
                watched_episodes,
                total_episodes,
                score: parse_score(&score),
            })
        })
        .collect::<Result<Vec<_>, OgladajAnimeError>>()?;

    Ok((items, 1))
}

fn reject_private_list(path: &str, document: &Html) -> Result<(), OgladajAnimeError> {
    let body_selector = selector("body");
    let is_private = document
        .select(&body_selector)
        .next()
        .map(element_text)
        .is_some_and(|text| text.contains("Ta lista anime jest prywatna"));

    if is_private {
        return Err(OgladajAnimeError::PrivateList {
            path: path.to_string(),
        });
    }

    Ok(())
}

fn parse_row_id(value: &str) -> Option<AnimeId> {
    value
        .strip_prefix("anime_list_item_")
        .and_then(|id| id.parse().ok())
}

fn anime_slug(href: &str) -> Option<CompactString> {
    href.strip_prefix("/anime/")
        .or_else(|| href.split_once("/anime/").map(|(_, slug)| slug))
        .map(|slug| slug.trim_matches('/'))
        .filter(|slug| !slug.is_empty())
        .map(|slug| slug.to_compact_string())
}

fn parse_progress(value: &str) -> (i32, Option<i32>) {
    let Some((watched, total)) = value.trim().split_once('/') else {
        return (0, None);
    };

    (
        parse_first_i32(watched).unwrap_or_default(),
        parse_first_i32(total),
    )
}

fn parse_score(value: &str) -> Option<i32> {
    let value = value.trim();
    (!value.is_empty()).then(|| value.parse().ok()).flatten()
}

fn parse_first_i32(value: &str) -> Option<i32> {
    let start = value.find(|char: char| char.is_ascii_digit())?;
    let digits = value[start..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect::<String>();

    digits.parse().ok()
}

pub(super) fn parse_type(value: &str) -> Option<AnimeType> {
    match value.trim().to_ascii_lowercase().as_str() {
        "tv" => Some(AnimeType::Tv),
        "movie" | "film" => Some(AnimeType::Movie),
        "ova" => Some(AnimeType::Ova),
        "ona" => Some(AnimeType::Ona),
        "special" | "specjal" | "speciale" => Some(AnimeType::Special),
        _ => None,
    }
}

fn parse_watch_status(value: &str) -> WatchStatus {
    match value.trim().to_lowercase().as_str() {
        "oglądam" | "ogladam" => WatchStatus::Watching,
        "obejrzane" => WatchStatus::Completed,
        "planuje" | "planuję" => WatchStatus::PlanToWatch,
        "wstrzymane" => WatchStatus::OnHold,
        "porzucone" | "nie oglądam" | "nie ogladam" => WatchStatus::Dropped,
        _ => WatchStatus::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_douluo_dalu_progress_from_fixture() {
        let html = include_str!("../../../../OGLADAJANIME/anime_list.html");
        let (items, page_count) = parse_list_page("/anime_list/746170", html).unwrap();

        assert_eq!(page_count, 1);

        let douluo_dalu = items
            .iter()
            .find(|item| item.slug == "douluo-dalu")
            .expect("Douluo Dalu row should be present in fixture");
        assert_eq!(douluo_dalu.id, 8613);
        assert_eq!(douluo_dalu.title, "Douluo Dalu");
        assert_eq!(douluo_dalu.watch_status, WatchStatus::Completed);
        assert_eq!(douluo_dalu.watched_episodes, 26);
        assert_eq!(douluo_dalu.total_episodes, Some(26));
        assert_eq!(douluo_dalu.anime_type, Some(AnimeType::Ona));

        let douluo_dalu_second_season = items
            .iter()
            .find(|item| item.slug == "douluo-dalu-2nd-season")
            .expect("Douluo Dalu 2nd Season row should be present in fixture");
        assert_eq!(douluo_dalu_second_season.id, 12913);
        assert_eq!(douluo_dalu_second_season.title, "Douluo Dalu 2nd Season");
        assert_eq!(douluo_dalu_second_season.watch_status, WatchStatus::Completed);
        assert_eq!(douluo_dalu_second_season.watched_episodes, 238);
        assert_eq!(douluo_dalu_second_season.total_episodes, Some(238));
        assert_eq!(douluo_dalu_second_season.anime_type, Some(AnimeType::Ona));
    }

    #[test]
    fn parses_decorated_progress_values() {
        let html = r#"
            <table id="my_anime_table">
                <tbody>
                    <tr id="anime_list_item_12913">
                        <td>43</td>
                        <td></td>
                        <td><a href="/anime/douluo-dalu-2nd-season">Douluo Dalu 2nd Season</a></td>
                        <td>Obejrzane</td>
                        <td>8</td>
                        <td><span>238</span> / <span>238</span> odc.</td>
                        <td>ONA</td>
                    </tr>
                </tbody>
            </table>
        "#;

        let (items, _) = parse_list_page("/anime_list/746170", html).unwrap();
        let item = items.first().expect("fixture row should parse");

        assert_eq!(item.watched_episodes, 238);
        assert_eq!(item.total_episodes, Some(238));
    }

    #[test]
    fn treats_not_watching_status_as_dropped() {
        let html = r#"
            <table id="my_anime_table">
                <tbody>
                    <tr id="anime_list_item_8853">
                        <td>32</td>
                        <td></td>
                        <td><a href="/anime/kuroshitsuji-2">Kuroshitsuji 2</a></td>
                        <td>Nie oglądam</td>
                        <td>0</td>
                        <td>12/12</td>
                        <td>TV</td>
                    </tr>
                </tbody>
            </table>
        "#;

        let (items, _) = parse_list_page("/anime_list/302395", html).unwrap();
        let item = items.first().expect("fixture row should parse");

        assert_eq!(item.watch_status, WatchStatus::Dropped);
    }

    #[test]
    fn preserves_unknown_and_blank_watch_statuses() {
        let row = |status: &str| {
            format!(
                r#"
            <table id="my_anime_table"><tbody><tr id="anime_list_item_123">
                <td>1</td><td></td><td><a href="/anime/example">Example</a></td>
                <td>{status}</td><td>8</td><td>3/12</td><td>TV</td>
            </tr></tbody></table>
        "#
            )
        };
        for (label, original) in [("Moja kategoria", Some("Moja kategoria")), ("", None)] {
            let (items, _) = parse_list_page("/anime_list/123", &row(label)).unwrap();
            let entry = &items[0];
            assert_eq!(entry.watch_status, WatchStatus::Unknown);
            assert_eq!(entry.raw_watch_status.as_deref(), original);
            assert_eq!(entry.score, Some(8));
            assert_eq!(entry.watched_episodes, 3);
        }
    }

    #[test]
    fn rejects_private_list_page() {
        let html = r#"
            <html>
                <body>
                    <p>Ta lista anime jest prywatna.</p>
                </body>
            </html>
        "#;

        let error = parse_list_page("/anime_list/547515", html).expect_err("private list should fail");

        assert!(matches!(error, OgladajAnimeError::PrivateList { .. }));
    }

    #[test]
    fn rejects_page_without_list_table() {
        let html = "<html><body><h1>Oglądaj Anime</h1></body></html>";

        assert!(matches!(
            parse_list_page("/anime_list/746170", html),
            Err(OgladajAnimeError::Parse { .. })
        ));
    }

    #[test]
    fn rejects_data_rows_with_unrecognized_ids() {
        let html = r#"
            <table id="my_anime_table">
                <tbody>
                    <tr id="new_row_8717">
                        <td>1</td>
                        <td></td>
                        <td><a href="/anime/killing-bites">Killing Bites</a></td>
                        <td>Obejrzane</td>
                        <td>8</td>
                        <td>12/12</td>
                        <td>TV</td>
                    </tr>
                </tbody>
            </table>
        "#;

        assert!(matches!(
            parse_list_page("/anime_list/746170", html),
            Err(OgladajAnimeError::Parse { .. })
        ));
    }

    #[test]
    fn accepts_an_empty_list_table() {
        let html = r#"<table id="my_anime_table"><tbody></tbody></table>"#;
        let (items, _) = parse_list_page("/anime_list/746170", html).unwrap();

        assert!(items.is_empty());
    }
}
