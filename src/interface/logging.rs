//! Human-readable stderr output and daily JSON logs beside the executable.

use tracing_appender::{non_blocking, non_blocking::WorkerGuard, rolling};
use tracing_subscriber::{
    EnvFilter, Layer as _, fmt, layer::SubscriberExt as _, util::SubscriberInitExt as _,
};

/// Initialise logging once and retain the guard until shutdown so file writes flush.
/// An unwritable installation directory leaves stderr logging available.
pub fn init() -> WorkerGuard {
    let file = rolling::RollingFileAppender::builder()
        .rotation(rolling::Rotation::DAILY)
        .filename_prefix("rustwave.log")
        .build(super::executable_directory());

    let filter = EnvFilter::try_from_env("RUSTWAVE_LOG").unwrap_or_else(|_| EnvFilter::new("info"));
    let console = fmt::layer().with_target(false);
    let subscriber = tracing_subscriber::registry();
    let (guard, result) = match file {
        Ok(appender) => {
            let (writer, guard) = non_blocking(appender);
            let file_layer = fmt::layer()
                .json()
                .with_writer(writer)
                .with_filter(EnvFilter::new("debug"));
            let result = subscriber
                .with(console.with_writer(std::io::stderr).with_filter(filter))
                .with(file_layer)
                .try_init();
            (guard, result)
        }
        Err(error) => {
            let (writer, guard) = non_blocking(std::io::stderr());
            let result = subscriber
                .with(console.with_writer(writer).with_filter(filter))
                .try_init();
            tracing::warn!(%error, "file logging unavailable");
            (guard, result)
        }
    };
    if let Err(error) = result {
        tracing::warn!(%error, "could not install logging subscriber");
    }
    guard
}
