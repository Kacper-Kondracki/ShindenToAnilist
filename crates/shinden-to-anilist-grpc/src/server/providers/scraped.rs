use std::{
    collections::HashSet,
    sync::Arc,
    time::Duration,
};

use shinden_to_anilist_core::{
    common::{
        AnimeId,
        MatchView,
    },
    matcher::DefaultMatcher,
    searcher::{
        Search,
        SearchMode,
    },
};
use tokio::time::{
    Instant,
    sleep_until,
};
use tokio_stream::{
    Stream,
    StreamExt,
};
use tokio_util::sync::CancellationToken;

use crate::{
    DatabaseState,
    error::ServiceError,
    matching::search_options,
    pb::{
        ErrorKind,
        SourceFetchPhase,
        SourceFetchProgress,
        SourceMatchResult,
        SourceProvider,
    },
};

const RECENT_TITLE_COUNT: usize = 5;
const ENTRY_PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

pub(super) trait ScrapedSourceFetchEvent {
    type Entry: MatchView + Send;

    fn into_parts(self) -> ScrapedSourceFetchEventParts<Self::Entry>;
}

pub(super) enum ScrapedSourceFetchEventParts<Entry> {
    Started {
        total_entries: usize,
    },
    Entry {
        current: usize,
        total_entries: usize,
        entry: Entry,
    },
}

pub(super) async fn collect_entries<E, S, Err>(
    provider: SourceProvider,
    mut stream: S,
    cancellation_token: CancellationToken,
    emit_progress: &mut impl FnMut(SourceFetchProgress) -> Result<(), ServiceError>,
) -> Result<(Vec<E::Entry>, SourceFetchProgress), ServiceError>
where
    E: ScrapedSourceFetchEvent,
    S: Stream<Item = Result<E, Err>> + Unpin,
    Err: Into<ServiceError>,
{
    emit_progress(super::super::source::source_progress(
        provider,
        SourceFetchPhase::FetchingList,
        0,
        0,
        "",
    ))?;

    let mut entries = Vec::new();
    let mut expected_entries = None;
    let mut pending_progress = None;
    let mut next_report = Instant::now();
    loop {
        let event = tokio::select! {
            biased;
            () = cancellation_token.cancelled() => {
                return Err(ServiceError::new(ErrorKind::Cancelled, "source fetch cancelled"));
            },
            () = sleep_until(next_report), if pending_progress.is_some() => {
                if let Some((current, total)) = pending_progress.take() {
                    emit_progress(entry_progress(provider, current, total, &entries))?;
                    next_report = Instant::now() + ENTRY_PROGRESS_INTERVAL;
                }
                continue;
            },
            event = stream.next() => event,
        };

        let Some(event) = event else {
            break;
        };

        match event.map_err(Into::into)?.into_parts() {
            ScrapedSourceFetchEventParts::Started { total_entries: total } => {
                expected_entries = Some(total);
                emit_progress(super::super::source::source_progress(
                    provider,
                    SourceFetchPhase::FetchingDetails,
                    0,
                    total as u64,
                    "",
                ))?;
            },
            ScrapedSourceFetchEventParts::Entry {
                current,
                total_entries: total,
                entry,
            } => {
                entries.push(entry);
                let (current, total) = (current as u64, total as u64);
                let now = Instant::now();
                if now >= next_report {
                    pending_progress = None;
                    emit_progress(entry_progress(provider, current, total, &entries))?;
                    next_report = now + ENTRY_PROGRESS_INTERVAL;
                } else {
                    pending_progress = Some((current, total));
                }
            },
        }
    }

    if expected_entries != Some(entries.len()) {
        return Err(ServiceError::new(
            ErrorKind::Unknown,
            "source fetch ended before all entries arrived",
        ));
    }
    let total = entries.len() as u64;
    let progress = entry_progress(provider, total, total, &entries);
    if pending_progress.is_some() {
        emit_progress(progress.clone())?;
    }
    Ok((entries, progress))
}

fn entry_progress(
    provider: SourceProvider,
    current: u64,
    total: u64,
    entries: &[impl MatchView],
) -> SourceFetchProgress {
    let recent_titles = entries[entries.len().saturating_sub(RECENT_TITLE_COUNT)..]
        .iter()
        .map(|entry| entry.title().to_owned())
        .collect::<Vec<_>>();
    let latest_title = recent_titles.last().cloned().unwrap_or_default();
    SourceFetchProgress {
        provider: provider.into(),
        phase: SourceFetchPhase::FetchingDetails.into(),
        current,
        total,
        latest_title,
        recent_titles,
    }
}

/// Optional enrichment uses the same matching policy as the desktop's final match.
pub(super) async fn uncertain_entries<L: Send + 'static>(
    database: Option<Arc<DatabaseState>>,
    list: L,
    match_list: fn(&L, &DatabaseState, Search, &DefaultMatcher) -> Vec<SourceMatchResult>,
) -> HashSet<AnimeId> {
    let Some(database) = database else {
        return HashSet::new();
    };
    tokio::task::spawn_blocking(move || {
        let options = search_options(None, SearchMode::Strict);
        let matcher = DefaultMatcher::strict_preset();
        match_list(&list, &database, options, &matcher)
            .into_iter()
            .filter(|entry| entry.winner.is_none())
            .map(|entry| entry.source_id)
            .collect()
    })
    .await
    .unwrap_or_else(|error| {
        tracing::warn!(%error, "could not select entries for metadata enrichment");
        HashSet::new()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestEntry(String);

    impl MatchView for TestEntry {
        fn title(&self) -> &str { &self.0 }
        fn normalized_title(&self) -> &str { "example" }
    }

    impl ScrapedSourceFetchEvent for ScrapedSourceFetchEventParts<TestEntry> {
        type Entry = TestEntry;

        fn into_parts(self) -> ScrapedSourceFetchEventParts<TestEntry> { self }
    }

    #[tokio::test]
    async fn coalesces_ready_entries_and_reports_the_final_count() {
        let total_entries = 256;
        let events = std::iter::once(ScrapedSourceFetchEventParts::Started { total_entries }).chain(
            (1..=total_entries).map(|current| ScrapedSourceFetchEventParts::Entry {
                current,
                total_entries,
                entry: TestEntry(format!("Title {current}")),
            }),
        );
        let stream = tokio_stream::iter(events.map(Ok::<_, ServiceError>));
        let mut reported_counts = Vec::new();

        let (entries, progress) = collect_entries(
            SourceProvider::AnimeZone,
            stream,
            CancellationToken::new(),
            &mut |progress| {
                if !progress.latest_title.is_empty() {
                    reported_counts.push(progress.current);
                }
                Ok(())
            },
        )
        .await
        .unwrap();

        assert_eq!(entries.len(), total_entries);
        assert_eq!(progress.total, total_entries as u64);
        assert_eq!(
            progress.recent_titles,
            ["Title 252", "Title 253", "Title 254", "Title 255", "Title 256"]
        );
        assert_eq!(reported_counts.first(), Some(&1));
        assert_eq!(reported_counts.last(), Some(&progress.total));
        assert!(reported_counts.len() < total_entries);
        assert!(reported_counts.windows(2).all(|counts| counts[0] < counts[1]));
    }
}
