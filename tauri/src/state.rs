use std::sync::Mutex;

use shinden_to_anilist_grpc::ShindenToAnilist;
use tokio_util::sync::CancellationToken;

pub(crate) const PRODUCT_NAME: &str = "ShindenToAnilist";

pub(crate) struct AppState {
    pub(crate) service: ShindenToAnilist,
    source_fetch: Mutex<SourceFetch>,
}

#[derive(Default)]
struct SourceFetch {
    latest_id: Option<u64>,
    active: Option<CancellationToken>,
}

impl AppState {
    pub(crate) fn new() -> Result<Self, reqwest::Error> {
        Ok(Self {
            service: ShindenToAnilist::new()?,
            source_fetch: Mutex::default(),
        })
    }

    pub(crate) fn start_source_fetch(&self, id: u64) -> CancellationToken {
        let mut fetch = self.source_fetch.lock().expect("source fetch lock");
        let token = CancellationToken::new();
        if fetch.latest_id.is_some_and(|latest| id <= latest) {
            token.cancel();
        } else {
            if let Some(previous) = fetch.active.replace(token.clone()) {
                previous.cancel();
            }
            fetch.latest_id = Some(id);
        }
        token
    }

    pub(crate) fn finish_source_fetch(&self, id: u64) {
        let mut fetch = self.source_fetch.lock().expect("source fetch lock");
        if fetch.latest_id == Some(id) {
            fetch.active = None;
        }
    }

    pub(crate) fn cancel_source_fetch(&self, id: Option<u64>) {
        let mut fetch = self.source_fetch.lock().expect("source fetch lock");
        if let Some(id) = id {
            if fetch.latest_id.is_some_and(|latest| id < latest) {
                return;
            }
            fetch.latest_id = Some(id);
        }
        if let Some(token) = fetch.active.take() {
            token.cancel();
        }
    }
}
