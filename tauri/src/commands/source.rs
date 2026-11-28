use shinden_to_anilist_grpc::{
    error::ServiceError,
    pb,
};
use tauri::{
    AppHandle,
    State,
    ipc::Channel,
};
use tokio_util::sync::CancellationToken;

use crate::{
    dto::{
        FetchSourceListResponseDto,
        GetSourceFullResponseDto,
        GetSourceIdsResponseDto,
        SourceFetchProgressDto,
        command_error,
        wire_numbers,
    },
    state::AppState,
};

#[tauri::command(rename_all = "camelCase")]
pub(crate) async fn fetch_source_list(
    app: AppHandle,
    state: State<'_, AppState>,
    request_id: u64,
    provider: i32,
    user: String,
    on_progress: Channel<SourceFetchProgressDto>,
) -> Result<FetchSourceListResponseDto, crate::dto::CommandErrorDto> {
    let cancellation = state.start_source_fetch(request_id);
    if cancellation.is_cancelled() {
        return Err(command_error(ServiceError::new(
            pb::ErrorKind::Cancelled,
            "source import cancelled",
        )));
    }
    let result = fetch(
        &app,
        &state,
        pb::FetchSourceListRequest { provider, user },
        &cancellation,
        |progress| {
            on_progress.send(progress.into()).map_err(|err| {
                ServiceError::caused_by(
                    pb::ErrorKind::Cancelled,
                    "source progress receiver disconnected",
                    err,
                )
            })
        },
    )
    .await
    .map(|response| FetchSourceListResponseDto {
        source_version: response.source_version.into(),
    })
    .map_err(command_error);

    state.finish_source_fetch(request_id);
    result
}

async fn fetch(
    app: &AppHandle,
    state: &AppState,
    request: pb::FetchSourceListRequest,
    cancellation: &CancellationToken,
    mut emit_progress: impl FnMut(pb::SourceFetchProgress) -> Result<(), ServiceError>,
) -> Result<pb::FetchSourceListResponse, ServiceError> {
    if cancellation.is_cancelled() {
        return Err(ServiceError::new(
            pb::ErrorKind::Cancelled,
            "source import cancelled",
        ));
    }
    #[cfg(any(target_os = "linux", windows))]
    if request.provider() == pb::SourceProvider::Shinden {
        emit_progress(pb::SourceFetchProgress {
            provider: request.provider,
            phase: pb::SourceFetchPhase::FetchingList.into(),
            ..Default::default()
        })?;
        let list = super::shinden_import::download(app, &request.user, cancellation).await?;
        let service = state.service.clone();
        let cancellation = cancellation.clone();
        let response = tokio::task::spawn_blocking(move || service.import_shinden_list(&list, &cancellation))
            .await
            .map_err(|err| {
                ServiceError::caused_by(pb::ErrorKind::Unknown, "join Shinden import task", err)
            })??;
        if let Some(progress) = response.progress.clone() {
            let _ = emit_progress(progress);
        }
        return Ok(response);
    }
    state
        .service
        .fetch_source_list_with_progress(request, cancellation.clone(), emit_progress)
        .await
}

#[tauri::command(rename_all = "camelCase")]
pub(crate) fn cancel_source_list_fetch(state: State<'_, AppState>, request_id: u64) {
    state.cancel_source_fetch(Some(request_id));
}

#[tauri::command(rename_all = "camelCase")]
pub(crate) async fn get_source_ids(
    state: State<'_, AppState>,
    sorted_by: Option<i32>,
) -> Result<GetSourceIdsResponseDto, crate::dto::CommandErrorDto> {
    state
        .service
        .get_source_ids(pb::GetSourceIdsRequest {
            sorted_by: sorted_by.unwrap_or_default(),
        })
        .await
        .map(|response| GetSourceIdsResponseDto {
            source_version: response.source_version.into(),
            ids: wire_numbers(response.ids),
        })
        .map_err(command_error)
}

#[tauri::command]
pub(crate) async fn get_source_full(
    state: State<'_, AppState>,
) -> Result<GetSourceFullResponseDto, crate::dto::CommandErrorDto> {
    state
        .service
        .get_source_full(pb::GetSourceFullRequest {})
        .await
        .map(|response| GetSourceFullResponseDto {
            source_version: response.source_version.into(),
            entries: response.entries.into_iter().map(Into::into).collect(),
        })
        .map_err(command_error)
}
