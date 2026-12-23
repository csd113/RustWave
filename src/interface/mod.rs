//! Native entry points sharing the same gateway and file operations.

pub mod cli;
pub mod daemon;
pub mod gui;
pub mod logging;

fn executable_directory() -> std::path::PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(std::path::PathBuf::from))
        .unwrap_or_else(|| ".".into())
}
