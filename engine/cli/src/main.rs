//! `inkplane`: read, change, check and export design documents, and offer all of it to language
//! models over the Model Context Protocol. Nothing here uses the network.

mod commands;
mod files;
mod flags;
mod http;
mod hub;
mod live;
mod mcp;
mod seat;

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match commands::run(&args) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("inkplane: {error}");
            ExitCode::from(2)
        }
    }
}
