use anyhow::{bail, Result};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

fn main() -> Result<()> {
    let args = std::env::args().collect::<Vec<_>>();
    match args.len() {
        0 | 1 => bail!("Missing <database path> and <command>"),
        2 => bail!("Missing <command>"),
        _ => {}
    }

    let command = &args[2];
    match command.as_str() {
        ".dbinfo" => {
            let mut file = File::open(&args[1])?;

            // Read 100-byte file header
            let mut header = [0u8; 100];
            file.read_exact(&mut header)?;

            // Read page size (bytes 16–17) in big-endian
            let page_size = u16::from_be_bytes([header[16], header[17]]);
            println!("database page size: {}", page_size);

            // Read Page 1 (starts at byte 100)
            file.seek(SeekFrom::Start(100))?;
            let mut page1 = vec![0u8; page_size as usize];
            file.read_exact(&mut page1)?;

            // Get number of cells from bytes 3–4 in page header
            let num_cells = u16::from_be_bytes([page1[3], page1[4]]);
            // Later: to get number of tables, parse each cell and check if it describes a "table"
            // For now, assume each cell is a table (simplification)
            let num_tables = num_cells;

            println!("number of tables: {}", num_tables);
        }
        _ => bail!("Missing or invalid command passed: {}", command),
    }

    Ok(())
}
