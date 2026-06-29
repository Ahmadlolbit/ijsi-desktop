//! Headless `ijsi` CLI: a thin front-end over `ijsi-core`.
//!
//! This binary is intentionally minimal for now. It will grow the parity command surface
//! (`refresh`, `s3`, `config`, `list`, `logs`, `check`, ...) as the engine modules land per
//! `docs/PLAN.md`. Keeping a CLI over the same engine makes the ported behaviour scriptable
//! and directly testable against the bash oracle.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("version") | Some("--version") | Some("-V") => {
            println!("ijsi {} ({})", env!("CARGO_PKG_VERSION"), ijsi_core::engine_info());
        }
        Some("help") | Some("--help") | Some("-h") | None => {
            print_usage();
        }
        Some(other) => {
            eprintln!("ijsi: unknown command: {other}\n");
            print_usage();
            std::process::exit(1);
        }
    }
}

fn print_usage() {
    println!(
        "ijsi {} - headless engine CLI for ijsi-desktop\n\n\
         USAGE\n  \
         ijsi version        Print version\n  \
         ijsi help           This help\n\n\
         More commands (refresh, s3, config, list, logs, check) arrive as the engine grows.",
        env!("CARGO_PKG_VERSION")
    );
}
