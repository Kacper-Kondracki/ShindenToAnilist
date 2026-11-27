use std::collections::HashMap;

use compact_str::CompactString;
use indexmap::IndexMap;
use serde::Deserialize;
use serde_json::json;

use super::{
    AnimeZoneError,
    AnimeZoneListItem,
};
use crate::converter::{
    database::AnimeType,
    exporter::WatchStatus,
    providers::scraping::ScrapeClient,
};

const LIST_API: &str = "/api/graph?_locale=pl";
const PAGE_SIZE: usize = 100;
const LIST_QUERY: &str = "
query ProfileStatusSeries($displayName: String!, $filter: UserSerieFilter!, $pagination: PaginationInput!, $sort: UserSerieSort!) {
  singleUser(by: {displayName: $displayName}) {
    series(filter: $filter, pagination: $pagination, sort: $sort) {
      items { progress progressCount rating serie { kind slug title subtitle category { name } episodesCount } }
      pagination { page limit total pages hasNext }
    }
  }
}";

#[derive(Deserialize)]
struct Response {
    data: Option<Data>,
    #[serde(default)]
    errors: Vec<GraphError>,
}

#[derive(Deserialize)]
struct GraphError {
    message: String,
    extensions: Option<GraphExtensions>,
}

#[derive(Deserialize)]
struct GraphExtensions {
    code: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Data {
    single_user: Option<User>,
}

#[derive(Deserialize)]
struct User {
    series: ListPage,
}

#[derive(Deserialize)]
struct ListPage {
    items: Vec<ProfileEntry>,
    pagination: Pagination,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Pagination {
    page: usize,
    limit: usize,
    total: usize,
    pages: usize,
    has_next: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProfileEntry {
    progress: Option<CompactString>,
    progress_count: Option<i32>,
    rating: Option<i32>,
    serie: Series,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Series {
    kind: String,
    slug: CompactString,
    title: CompactString,
    subtitle: Option<CompactString>,
    category: Option<Category>,
    episodes_count: Option<i32>,
}

#[derive(Deserialize)]
struct Category {
    name: String,
}

pub(super) async fn fetch_list(
    client: &ScrapeClient,
    username: &str,
) -> Result<Vec<AnimeZoneListItem>, AnimeZoneError> {
    collect_list(|page| {
        let request = json!({
            "operationName": "ProfileStatusSeries",
            "query": LIST_QUERY,
            "variables": {
                "displayName": username,
                "filter": {},
                "pagination": { "page": page, "limit": PAGE_SIZE },
                "sort": { "field": "UPDATED_AT", "direction": "DESC" }
            }
        });
        async move { Ok(client.post_json(LIST_API, &request).await?) }
    })
    .await
}

async fn collect_list<F: Future<Output = Result<String, AnimeZoneError>>>(
    mut fetch_page: impl FnMut(usize) -> F,
) -> Result<Vec<AnimeZoneListItem>, AnimeZoneError> {
    let mut page = 1;
    let mut expected_list = None;
    let mut items = IndexMap::new();
    let mut first_pages = HashMap::new();
    loop {
        let body = fetch_page(page).await?;
        let response = parse_page(&body)?;
        let pagination = response.pagination;
        pagination.validate(page, response.items.len())?;
        let list = (pagination.limit, pagination.total);
        if *expected_list.get_or_insert(list) != list {
            return Err(AnimeZoneError::ListChanged);
        }

        for item in response.items {
            let first_page = first_pages.entry(item.serie.slug.clone()).or_insert(page);
            if *first_page != page {
                return Err(AnimeZoneError::ListChanged);
            }
            if let Some(item) = item.into_list_item()? {
                items.entry(item.slug.clone()).or_insert(item);
            }
        }
        if !pagination.has_next {
            return Ok(items.into_values().collect());
        }
        page += 1;
    }
}

fn parse_page(body: &str) -> Result<ListPage, AnimeZoneError> {
    let response: Response = serde_json::from_str(body).map_err(|error| parse_error(error.to_string()))?;
    if let Some(error) = response.errors.into_iter().next() {
        return Err(
            match error.extensions.and_then(|extensions| extensions.code).as_deref() {
                Some("NOT_FOUND") => AnimeZoneError::ListNotFound,
                Some("FORBIDDEN" | "UNAUTHORIZED") => AnimeZoneError::PrivateList,
                _ => parse_error(error.message),
            },
        );
    }
    response
        .data
        .and_then(|data| data.single_user)
        .map(|user| user.series)
        .ok_or_else(|| parse_error("profile list data is missing"))
}

impl Pagination {
    fn validate(&self, requested_page: usize, items: usize) -> Result<(), AnimeZoneError> {
        if self.limit == 0 || self.limit > PAGE_SIZE {
            return Err(parse_error("invalid page size"));
        }
        let pages = self.total.div_ceil(self.limit);
        let offset = (requested_page - 1).saturating_mul(self.limit);
        if self.page != requested_page
            || self.pages != pages
            || self.page > pages.max(1)
            || self.has_next != (self.page < pages)
            || items != self.total.saturating_sub(offset).min(self.limit)
        {
            return Err(parse_error("inconsistent list pagination"));
        }
        Ok(())
    }
}

impl ProfileEntry {
    fn into_list_item(self) -> Result<Option<AnimeZoneListItem>, AnimeZoneError> {
        let progress = self
            .progress
            .as_deref()
            .map(str::trim)
            .filter(|label| !label.is_empty());
        let watch_status = match progress {
            Some("IN_PROGRESS") => WatchStatus::Watching,
            Some("PLANNING") => WatchStatus::PlanToWatch,
            Some("COMPLETED") => WatchStatus::Completed,
            Some("ON_HOLD") => WatchStatus::OnHold,
            Some("ABANDONED") => WatchStatus::Dropped,
            _ => WatchStatus::Unknown,
        };
        let unset = matches!(progress, None | Some("NONE"));
        if self.serie.kind != "WATCHABLE" || (unset && self.rating.is_none()) {
            return Ok(None);
        }
        if self.serie.slug.is_empty()
            || !self
                .serie
                .slug
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
            || self.serie.title.trim().is_empty()
        {
            return Err(parse_error("profile entry has an invalid series slug or title"));
        }

        Ok(Some(AnimeZoneListItem {
            watch_status,
            watched_episodes: self.progress_count.unwrap_or_default(),
            raw_watch_status: progress
                .filter(|_| watch_status == WatchStatus::Unknown && !unset)
                .map(Into::into),
            alternative_title: self.serie.subtitle.filter(|title| !title.trim().is_empty()),
            anime_type: self
                .serie
                .category
                .and_then(|category| parse_type(&category.name)),
            episodes: self.serie.episodes_count,
            slug: self.serie.slug,
            title: self.serie.title,
            score: self.rating,
        }))
    }
}

fn parse_type(value: &str) -> Option<AnimeType> {
    match value.trim().to_ascii_lowercase().as_str() {
        "tv" => Some(AnimeType::Tv),
        "film" | "movie" => Some(AnimeType::Movie),
        "ova" => Some(AnimeType::Ova),
        "ona" => Some(AnimeType::Ona),
        "special" | "specjal" | "specjalne" => Some(AnimeType::Special),
        _ => None,
    }
}

fn parse_error(message: impl Into<String>) -> AnimeZoneError {
    AnimeZoneError::Parse {
        path: LIST_API.to_string(),
        message: message.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(slug: &str, progress: &str, score: Option<i32>) -> serde_json::Value {
        json!({
            "progress": progress, "progressCount": 3, "rating": score,
            "serie": { "kind": "WATCHABLE", "slug": slug, "title": slug, "subtitle": null,
                "category": {"name": "TV"}, "episodesCount": 12 }
        })
    }

    fn response(page: usize, total: usize, items: Vec<serde_json::Value>) -> String {
        json!({"data": {"singleUser": {"series": {
            "items": items,
            "pagination": {"page": page, "limit": 2, "total": total,
                "pages": total.div_ceil(2), "hasNext": page < total.div_ceil(2)}
        }}}})
        .to_string()
    }

    #[tokio::test]
    async fn combines_pages_and_keeps_ratings_independent_of_status() {
        let items = collect_list(|page| async move {
            Ok(match page {
                1 => response(
                    1,
                    4,
                    vec![
                        entry("rated", "NONE", Some(8)),
                        entry("active", "IN_PROGRESS", None),
                    ],
                ),
                2 => response(
                    2,
                    4,
                    vec![
                        entry("completed", "COMPLETED", None),
                        entry("favorite", "NONE", None),
                    ],
                ),
                _ => panic!("unexpected page {page}"),
            })
        })
        .await
        .unwrap();
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].watch_status, WatchStatus::Unknown);
        assert_eq!(items[0].score, Some(8));
        assert_eq!(items[1].watch_status, WatchStatus::Watching);
        assert_eq!(items[1].watched_episodes, 3);
        assert_eq!(items[1].episodes, Some(12));
    }

    #[tokio::test]
    async fn rejects_overlapping_pages_even_when_the_duplicate_is_filtered_out() {
        let result = collect_list(|page| async move {
            Ok(match page {
                1 => response(
                    1,
                    4,
                    vec![
                        entry("active", "IN_PROGRESS", None),
                        entry("favorite", "NONE", None),
                    ],
                ),
                2 => response(
                    2,
                    4,
                    vec![
                        entry("favorite", "NONE", None),
                        entry("completed", "COMPLETED", None),
                    ],
                ),
                _ => panic!("unexpected page {page}"),
            })
        })
        .await;

        assert!(matches!(result, Err(AnimeZoneError::ListChanged)));
    }

    #[tokio::test]
    async fn accepts_empty_response_and_rejects_corrupt_later_page() {
        let empty = collect_list(|page| async move { Ok(response(page, 0, vec![])) })
            .await
            .unwrap();
        assert!(empty.is_empty());
        let broken = collect_list(|page| async move {
            Ok(match page {
                1 => response(
                    1,
                    3,
                    vec![entry("first", "ON_HOLD", None), entry("second", "PLANNING", None)],
                ),
                2 => response(2, 3, vec![]),
                _ => panic!("unexpected page {page}"),
            })
        })
        .await;
        assert!(matches!(broken, Err(AnimeZoneError::Parse { .. })));
    }

    #[tokio::test]
    async fn rejects_graphql_errors_in_an_http_success_body() {
        let error = collect_list(|_| async {
            Ok(
                r#"{"errors":[{"message":"Resource not found.","extensions":{"code":"NOT_FOUND"}}]}"#
                    .to_owned(),
            )
        })
        .await
        .unwrap_err();
        assert!(matches!(error, AnimeZoneError::ListNotFound));
    }
}
