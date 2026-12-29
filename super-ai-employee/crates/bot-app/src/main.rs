use anyhow::Result;
use std::env;

fn main() -> Result<()> {
    let raw_args: Vec<String> = env::args().skip(1).collect();
    bot_app::cli::run(&raw_args)
}
