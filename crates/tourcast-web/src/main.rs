//! tourcast server.

#[cfg(feature = "ssr")]
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    use leptos::logging::log;
    use leptos::prelude::get_configuration;
    use std::path::PathBuf;

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,tourcast=debug".into()),
        )
        .init();

    let configuration = get_configuration(None)?;
    let addr = configuration.leptos_options.site_addr;
    let leptos_options = configuration.leptos_options;

    // Resolved from the environment so the binary works from anywhere, not
    // just from the workspace root.
    let workspace_root = std::env::var("TOURCAST_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    let data_dir = std::env::var("TOURCAST_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| workspace_root.join("data"));

    let router =
        tourcast_web::server::build_router(leptos_options, workspace_root, data_dir).await?;

    let listener = tokio::net::TcpListener::bind(&addr).await?;
    log!("tourcast listening on http://{addr}");
    axum::serve(listener, router.into_make_service()).await?;

    Ok(())
}

/// Building the binary without the `ssr` feature is a mistake, not a no-op.
#[cfg(not(feature = "ssr"))]
fn main() {
    eprintln!("tourcast-web must be built with --features ssr to run as a server");
    std::process::exit(1);
}
