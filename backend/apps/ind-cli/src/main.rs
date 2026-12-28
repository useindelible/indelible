//! `ind`: the Indelible command line. It talks to an instance's MCP endpoint with an API
//! key, so it can do exactly what that key allows.

mod cli;
mod commands;
mod output;
mod session;
mod settings;

use std::process::ExitCode;

use clap::Parser;

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let cli = cli::Cli::parse();
    match commands::run(cli).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ind: {error:#}");
            ExitCode::FAILURE
        }
    }
}
