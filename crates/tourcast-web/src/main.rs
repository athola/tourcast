//! Tourcast server.

#[cfg(feature = "ssr")]
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    use tracing_subscriber::EnvFilter;

    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    let options = leptos::prelude::get_configuration(None)?.leptos_options;
    let addr = options.site_addr;

    // Not under `out/`, so `make clean` does not delete job history.
    let data_dir = std::env::var("TOURCAST_DATA").unwrap_or_else(|_| "data".to_owned());
    let router = tourcast_web::server::build_router(options, data_dir.into()).await?;

    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!("listening on http://{addr}");
    axum::serve(listener, router).await?;
    Ok(())
}

/// Building the binary without `ssr` is a mistake, not a no-op.
#[cfg(not(feature = "ssr"))]
fn main() {
    eprintln!("tourcast-web must be built with --features ssr to run as a server");
    std::process::exit(1);
}
