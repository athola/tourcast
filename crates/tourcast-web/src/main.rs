//! Tourcast server.

#[cfg(feature = "ssr")]
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    use camino::Utf8PathBuf;
    use leptos::logging::log;
    use leptos::prelude::get_configuration;

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,tourcast=debug".into()),
        )
        .init();

    let configuration = get_configuration(None)?;
    let addr = configuration.leptos_options.site_addr;
    let leptos_options = configuration.leptos_options;

    // Job records and capture working directories. Kept out of `out/` so
    // `make clean` does not delete job history.
    let data_dir: Utf8PathBuf = std::env::var("TOURCAST_DATA")
        .unwrap_or_else(|_| "data".to_owned())
        .into();

    let router = tourcast_web::server::build_router(leptos_options, data_dir).await?;

    let listener = tokio::net::TcpListener::bind(&addr).await?;
    log!("tourcast listening on http://{addr}");
    axum::serve(listener, router.into_make_service()).await?;

    Ok(())
}

/// Building the binary without `ssr` is a mistake, not a no-op.
#[cfg(not(feature = "ssr"))]
fn main() {
    eprintln!("tourcast-web must be built with --features ssr to run as a server");
    std::process::exit(1);
}
