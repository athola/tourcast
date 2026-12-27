//! Server-side wiring: the axum router and the job queue behind it.

use std::sync::Arc;

use axum::Router;
use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::get;
use camino::Utf8PathBuf;
use leptos::prelude::{LeptosOptions, provide_context};
use leptos_axum::{LeptosRoutes, generate_route_list};
use tourcast_core::JobId;
use tourcast_jobs::{FileStore, JobQueue, StoreError, TourcastPipeline};
use tower_http::services::ServeFile;

use crate::app::{App, shell};

/// What server functions find in context.
pub type Queue = Arc<JobQueue<TourcastPipeline>>;

/// Build the axum router with Leptos routes and server functions mounted.
pub async fn build_router(
    leptos_options: LeptosOptions,
    data_dir: Utf8PathBuf,
) -> Result<Router, StoreError> {
    let pipeline = TourcastPipeline::new(data_dir.join("work"));
    let queue: Queue =
        Arc::new(JobQueue::new(FileStore::new(data_dir.join("jobs")), pipeline).await?);

    Ok(Router::new()
        .route("/cuts/{id}", get(cut).with_state(Arc::clone(&queue)))
        .leptos_routes_with_context(
            &leptos_options,
            generate_route_list(App),
            move || provide_context(Arc::clone(&queue)),
            {
                let options = leptos_options.clone();
                move || shell(options.clone())
            },
        )
        .fallback(leptos_axum::file_and_error_handler(shell))
        .with_state(leptos_options))
}

/// A finished cut, seekable. Its watermark, if it needs one, is already burned
/// in by the pipeline.
async fn cut(
    State(queue): State<Queue>,
    Path(id): Path<String>,
    request: Request,
) -> Result<impl IntoResponse, StatusCode> {
    let job = queue
        .job(&JobId::new(id))
        .await
        .map_err(|_| StatusCode::NOT_FOUND)?;
    let output = job.status.output.ok_or(StatusCode::NOT_FOUND)?;
    ServeFile::new(output)
        .try_call(request)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}
