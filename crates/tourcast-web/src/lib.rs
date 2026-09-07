//! tourcast web front end and server.

pub mod app;

#[cfg(feature = "ssr")]
pub mod server;

/// Browser entry point, called by the generated wasm glue.
#[cfg(feature = "hydrate")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn hydrate() {
    console_error_panic_hook::set_once();
    leptos::mount::hydrate_body(app::App);
}
