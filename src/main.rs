use anyhow::{bail, Result};
use codecrafters_sqlite::structs::command::Command;
use std::fs::File;

fn main() -> Result<()> {
    let args = std::env::args().collect::<Vec<_>>();
    match args.len() {
        0 | 1 => bail!("Missing <database path> and <command>"),
        2 => bail!("Missing <command>"),
        _ => {}
    }

    let command = Command::from_str(&args[2])
        .ok_or_else(|| anyhow::anyhow!("Missing or invalid command passed: {}", &args[2]))?;

    let db_path = &args[1];
    let mut file = File::open(db_path)?;

    match command {
        Command::DotDbInfo => command.handle_dbinfo(&mut file)?,
        Command::DotTables => command.handle_tables(&mut file)?,
        Command::Query(ref query) => command.handle_query(&mut file, query)?,
    }
    Ok(())
}
