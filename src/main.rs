use anyhow::{bail, Result};
use codecrafters_sqlite::structs::command::Command;
use memmap2::Mmap;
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
    let file = File::open(db_path)?;
    let file_map: Mmap = unsafe { Mmap::map(&file)? };

    match command {
        Command::DotDbInfo => command.handle_dbinfo(&file_map)?,
        Command::DotTables => command.handle_tables(&file_map)?,
        Command::Query(ref query) => command.handle_query(&file_map, query)?,
    }
    Ok(())
}
