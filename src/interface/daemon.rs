//! Runtime and listener setup for the standalone and desktop HTTP services.

use crate::{
    gateway::{api, state::AppState},
    storage::configuration,
};
use std::{net::SocketAddr, thread};
use tokio::runtime::Builder;

/// Run the full gateway on the command-line or configured bind address.
///
/// # Errors
///
/// Returns an error if configuration, runtime creation or serving fails.
pub fn serve(bind: Option<SocketAddr>) -> Result<(), String> {
    let address = match bind {
        Some(value) => value,
        None => configuration::bind_address()?,
    };
    run(
        Builder::new_multi_thread(),
        address,
        api::full_router(AppState::new(true)),
    )
}

pub(super) fn start_gui_server() {
    let result = thread::Builder::new()
        .name("rustwave-api".into())
        .spawn(|| {
            let result = configuration::bind_address().and_then(|address| {
                run(
                    Builder::new_current_thread(),
                    address,
                    api::gui_router(AppState::new(false)),
                )
            });
            if let Err(error) = result {
                tracing::error!("GUI API server error: {error}");
            }
        });
    if let Err(error) = result {
        tracing::error!("failed to start GUI API thread: {error}");
    }
}

fn run(mut runtime: Builder, address: SocketAddr, router: axum::Router) -> Result<(), String> {
    runtime
        .enable_all()
        .build()
        .map_err(|e| format!("failed to build Tokio runtime: {e}"))?
        .block_on(api::run_server(router, address))
        .map_err(|e| format!("server error: {e}"))
}
