//! Server-side wiring: the axum router and the job queue behind it.

use std::sync::Arc;

use axum::Router;
use camino::Utf8PathBuf;
use leptos::prelude::{LeptosOptions, provide_context};
use leptos_axum::{LeptosRoutes, generate_route_list};
use tourcast_jobs::{FileStore, JobQueue, StoreError, TourcastPipeline};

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
