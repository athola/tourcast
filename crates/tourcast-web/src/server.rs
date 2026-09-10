//! Server-side wiring: shared state and the axum router.

use std::sync::Arc;

use axum::Router;
use camino::Utf8PathBuf;
use leptos::prelude::LeptosOptions;
use leptos_axum::{LeptosRoutes, generate_route_list};
use tourcast_jobs::{FileStore, JobQueue, StoreError, TourcastPipeline};

use crate::app::{App, shell};

/// State shared with server functions.
///
/// Cloned into every request, so the queue sits behind an `Arc`.
#[derive(Clone)]
pub struct AppState {
    /// Leptos configuration, needed by the static file handler.
    pub leptos_options: LeptosOptions,
    /// The job queue.
    pub queue: Arc<JobQueue<TourcastPipeline>>,
}

impl axum::extract::FromRef<AppState> for LeptosOptions {
    fn from_ref(state: &AppState) -> Self {
        state.leptos_options.clone()
    }
}

/// Build the axum router with Leptos routes and server functions mounted.
pub async fn build_router(
    leptos_options: LeptosOptions,
    data_dir: Utf8PathBuf,
) -> Result<Router, StoreError> {
    let pipeline = TourcastPipeline::new(data_dir.join("work"));
    let store = FileStore::new(data_dir.join("jobs"));
    let queue = Arc::new(JobQueue::new(store, pipeline).await?);

    let state = AppState {
        leptos_options,
        queue,
    };
    let routes = generate_route_list(App);
    let context_state = state.clone();

    Ok(Router::new()
        .leptos_routes_with_context(
            &state,
            routes,
            move || leptos::prelude::provide_context(context_state.clone()),
            {
                let options = state.leptos_options.clone();
                move || shell(options.clone())
            },
        )
        .fallback(leptos_axum::file_and_error_handler::<AppState, _>(shell))
        .with_state(state))
}
