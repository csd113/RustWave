//! Command-line parsing and dispatch for the single native executable.

use super::{daemon, gui, logging};
use crate::transports::audio;
use clap::{CommandFactory as _, Parser, Subcommand};
use std::{
    fmt::Arguments,
    io::{self, Write as _},
    net::SocketAddr,
    path::PathBuf,
    process::ExitCode,
};

#[derive(Parser)]
#[command(name = "rustwave-cli", version, about = "RustWave local gateway and audio codec", long_about = None)]
struct Cli {
    /// Launch the drag-and-drop GUI.
    #[arg(long)]
    gui: bool,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Launch the drag-and-drop GUI.
    Gui,
    /// Start the full HTTP API on 127.0.0.1:7071 by default.
    Serve {
        #[arg(short, long, value_name = "ADDR")]
        bind: Option<SocketAddr>,
    },
    /// Encode a file into an AFSK WAV
    Encode {
        #[arg(short, long, value_name = "FILE")]
        input: PathBuf,
        #[arg(short, long, value_name = "FILE")]
        output: PathBuf,
    },
    /// Decode an AFSK WAV — restores the original filename automatically
    Decode {
        #[arg(short, long, value_name = "FILE")]
        input: PathBuf,
        #[arg(short, long, value_name = "FILE")]
        output: Option<PathBuf>,
    },
}

/// Parse the command line and report a native process exit code.
pub fn run() -> ExitCode {
    let cli = Cli::parse();
    let _guard = logging::init();
    match execute(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            if let Err(write_error) = write_stderr_line(format_args!("error: {error}")) {
                tracing::error!(%write_error, %error, "cannot report CLI error");
            }
            ExitCode::FAILURE
        }
    }
}

fn execute(cli: Cli) -> Result<(), String> {
    let command = if cli.gui {
        Some(Command::Gui)
    } else {
        cli.command
    };
    match command {
        Some(Command::Gui) => gui::run().map_err(|e| format!("GUI error: {e}")),
        Some(Command::Serve { bind }) => daemon::serve(bind),
        Some(Command::Encode { input, output }) => {
            let file = audio::encode_file_progress(&input, &output, |_| {})?;
            let name = input.file_name().unwrap_or_default().to_string_lossy();
            write_stderr_line(format_args!(
                "encoded '{name}' ({} byte{}) -> {} ({:.2} s)",
                file.bytes,
                plural(file.bytes),
                output.display(),
                file.seconds,
            ))
        }
        Some(Command::Decode { input, output }) => {
            let file = audio::decode_file_progress(&input, output, None, |_| {})?;
            write_stderr_line(format_args!(
                "decoded {} byte{} -> '{}' (original filename: '{}')",
                file.bytes,
                plural(file.bytes),
                file.path.display(),
                file.filename,
            ))
        }
        None => {
            Cli::command().print_help().map_err(|e| e.to_string())?;
            write_stderr_line(format_args!(""))
        }
    }
}

const fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

fn write_stderr_line(args: Arguments<'_>) -> Result<(), String> {
    let mut stderr = io::stderr().lock();
    writeln!(stderr, "{args}").map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_both_gui_forms_and_optional_decode_output() -> Result<(), clap::Error> {
        assert!(Cli::try_parse_from(["rustwave-cli", "--gui"])?.gui);
        assert!(matches!(
            Cli::try_parse_from(["rustwave-cli", "gui"])?.command,
            Some(Command::Gui)
        ));
        assert!(matches!(
            Cli::try_parse_from(["rustwave-cli", "decode", "-i", "file.wav"])?.command,
            Some(Command::Decode { output: None, .. })
        ));
        Ok(())
    }
}
