use std::process::ExitCode;

use purge_deps::{Config, cli, run};

/// Binary entry: parse argv, then run the library.
///
/// Example: `purge-deps -p ./apps -e dist` parses flags, builds config, and purges.
/// Exits 1 if the walk fails or any delete fails.
fn main() -> ExitCode {
    let config = Config::from(cli::parse());
    match run(config) {
        Ok(report) if report.failed.is_empty() => ExitCode::SUCCESS,
        Ok(_) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("Error: {error}");
            ExitCode::FAILURE
        }
    }
}
