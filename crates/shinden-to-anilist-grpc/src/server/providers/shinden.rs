use rayon::prelude::*;
use shinden_to_anilist_core::{
    common::AnimeList,
    matcher::{
        DefaultMatcher,
        Matcher,
        MatcherFinalizer,
    },
    providers::shinden::{
        ShindenList,
        ShindenListLoad,
    },
    searcher::SearcherAnimeExt,
};
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;
use tracing::info;

use super::super::{
    SHINDEN_FETCH_TIMEOUT,
    ShindenToAnilist,
};
use crate::{
    DatabaseState,
    error::ServiceError,
    pb::{
        ErrorKind,
        FetchShindenListRequest,
        FetchShindenListResponse,
        FetchSourceListRequest,
        FetchSourceListResponse,
        ShindenMatchResult,
        SourceFetchPhase,
        SourceFetchProgress,
        SourceMatchResult,
        SourceProvider,
    },
    source::SourceList,
};

pub(in crate::server) async fn fetch_source_list(
    service: &ShindenToAnilist,
    request: FetchSourceListRequest,
    cancellation: &CancellationToken,
    mut emit_progress: impl FnMut(SourceFetchProgress) -> Result<(), ServiceError>,
) -> Result<FetchSourceListResponse, ServiceError> {
    let user_id = request.user.parse::<u64>().map_err(|error| {
        ServiceError::caused_by(ErrorKind::InvalidSourceUser, "parse Shinden user ID", error)
    })?;

    emit_progress(super::super::source::source_progress(
        SourceProvider::Shinden,
        SourceFetchPhase::FetchingList,
        0,
        0,
        "",
    ))?;

    let response = store_list(service, fetch_list(service, user_id).await?, cancellation)?;
    if let Some(progress) = response.progress.clone() {
        let _ = emit_progress(progress);
    }
    Ok(response)
}

impl ShindenToAnilist {
    #[tracing::instrument(skip_all, name = "app.import_shinden_list")]
    pub fn import_shinden_list(
        &self,
        mut json: &[u8],
        cancellation: &CancellationToken,
    ) -> Result<FetchSourceListResponse, ServiceError> {
        let list = ShindenList::from_reader(&mut json)?;
        store_list(self, list, cancellation)
    }
}

fn store_list(
    service: &ShindenToAnilist,
    list: ShindenList,
    cancellation: &CancellationToken,
) -> Result<FetchSourceListResponse, ServiceError> {
    let _write = service.lock_source_write(cancellation)?;
    let total_entries = list.len() as u64;
    let source_version = service.source_list.store(SourceList::Shinden(list.clone()));
    service.shinden_list.store(list);

    info!(
        provider = "Shinden",
        source_version, total_entries, "source list fetched"
    );
    Ok(FetchSourceListResponse {
        source_version,
        progress: Some(super::super::source::source_progress(
            SourceProvider::Shinden,
            SourceFetchPhase::Done,
            total_entries,
            total_entries,
            "",
        )),
        done: true,
    })
}

pub(in crate::server) async fn fetch_legacy_list(
    service: &ShindenToAnilist,
    request: FetchShindenListRequest,
) -> Result<FetchShindenListResponse, ServiceError> {
    let shinden = fetch_list(service, request.id).await?;
    let entries = shinden.len();

    let _write = service.lock_source_write(&CancellationToken::new())?;
    service.source_list.store(SourceList::Shinden(shinden.clone()));
    let shinden_version = service.shinden_list.store(shinden);
    info!(shinden_version, entries, "shinden list fetched");

    Ok(FetchShindenListResponse { shinden_version })
}

pub(in crate::server) fn match_legacy_list(
    shinden: &ShindenList,
    database: &DatabaseState,
    options: shinden_to_anilist_core::searcher::Search,
    matcher: &DefaultMatcher,
) -> Vec<ShindenMatchResult> {
    let mut results = shinden
        .par_values()
        .map(|entry| entry.search_by_title_ref(&database.database, &database.searcher, options))
        .map(|(entry, candidates)| (entry.id(), matcher.score_candidates(entry, &candidates, 0.5)))
        .collect::<Vec<_>>();

    results.iter_mut().map(|(_, result)| result).finalize_matches();
    results
        .into_iter()
        .map(ShindenMatchResult::from)
        .collect::<Vec<_>>()
}

pub(in crate::server) fn match_source_list(
    shinden: &ShindenList,
    database: &DatabaseState,
    options: shinden_to_anilist_core::searcher::Search,
    matcher: &DefaultMatcher,
) -> Vec<SourceMatchResult> {
    let mut results = shinden
        .par_values()
        .map(|entry| entry.search_by_title_ref(&database.database, &database.searcher, options))
        .map(|(entry, candidates)| (entry.id(), matcher.score_candidates(entry, &candidates, 0.5)))
        .collect::<Vec<_>>();

    results.iter_mut().map(|(_, result)| result).finalize_matches();
    results
        .into_iter()
        .map(SourceMatchResult::from)
        .collect::<Vec<_>>()
}

async fn fetch_list(service: &ShindenToAnilist, user_id: u64) -> Result<ShindenList, ServiceError> {
    let shinden = ShindenList::get_from_shinden(service.http_clients.shinden(), user_id);
    timeout(SHINDEN_FETCH_TIMEOUT, shinden)
        .await
        .map_err(|_| {
            ServiceError::new(
                ErrorKind::DeadlineExceeded,
                format!(
                    "shinden list could not be fetched within {} seconds",
                    SHINDEN_FETCH_TIMEOUT.as_secs()
                ),
            )
        })?
        .map_err(ServiceError::from)
}
