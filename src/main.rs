use anyhow::{bail, Result};
use std::fs::File;
use std::io::prelude::*;
use std::str;

fn main() -> Result<()> {
    // Parse arguments
    let args = std::env::args().collect::<Vec<_>>();
    match args.len() {
        0 | 1 => bail!("Missing <database path> and <command>"),
        2 => bail!("Missing <command>"),
        _ => {}
    }

    // Parse command and act accordingly
    let command = &args[2];
    match command.as_str() {
        ".dbinfo" => {
            let mut file = File::open(&args[1])?;
            let mut header = [0; 100];
            file.read_exact(&mut header)?;
            //println!("Header: {:02X?}", header);

            // The page size is stored at the 16th byte offset, using 2 bytes in big-endian order
            #[allow(unused_variables)]
            let page_size = u16::from_be_bytes([header[16], header[17]]);

            // You can use print statements as follows for debugging, they'll be visible when running tests.
            // eprintln!("Logs from your program will appear here!");
            // Uncomment this block to pass the first stage
            println!("database page size: {}", page_size);

            let mut leaf_page = vec![0; page_size as usize];
            file.read_exact(&mut leaf_page)?;
            let num_cells = u16::from_be_bytes([leaf_page[3], leaf_page[4]]);
            println!("number of tables: {}", num_cells);
        }
        ".tables" => {
            let mut file = File::open(&args[1])?;
            let mut header = [0; 100];
            file.read_exact(&mut header)?;
            //println!("Header: {:02X?}", header);

            // The page size is stored at the 16th byte offset, using 2 bytes in big-endian order
            #[allow(unused_variables)]
            let page_size = u16::from_be_bytes([header[16], header[17]]);

            // You can use print statements as follows for debugging, they'll be visible when running tests.
            // eprintln!("Logs from your program will appear here!");
            // Uncomment this block to pass the first stage
            //println!("database page size: {}", page_size);

            let mut leaf_page = vec![0; page_size as usize];
            file.read_exact(&mut leaf_page)?;
            let b_tree_page_type = u8::from_be_bytes([leaf_page[0]]);
            //println!("b-tree page type: {}", b_tree_page_type);
            let num_cells = u16::from_be_bytes([leaf_page[3], leaf_page[4]]);
            //println!("number of cells: {}", num_cells);
            //let cell_content_offset = u16::from_be_bytes([leaf_page[5], leaf_page[6]]);
            //println!("cell content offset: {}", cell_content_offset);
            let cell_pointer_offset = match b_tree_page_type {
                2 | 5 => 12,  // interior page
                10 | 13 => 8, // leaf page
                _ => bail!("Unknown B-tree page type: {}", b_tree_page_type),
            } as usize;
            //println!("cell pointer offset: {}", cell_pointer_offset);
            //println!("Leaf page: {:02X?}", leaf_page);

            let mut table_names = Vec::new();
            for i in 0..num_cells as usize {
                let cell_offset = u16::from_be_bytes([
                    leaf_page[cell_pointer_offset + i * 2],
                    leaf_page[cell_pointer_offset + i * 2 + 1],
                ]) as usize;

                let cell_data = &leaf_page[cell_offset - 100..cell_offset + 10];
                // Process cell_data to extract table information
                // For now, just print the offset
                //println!("Cell {} offset: {} data: {:02X?}", i, cell_offset, cell_data);

                let (_record_size, record_size_len) = decode_varint(&cell_data[0..9]);
                //println!("record size: {}", record_size);
                let (_row_id, rowid_len) =
                    decode_varint(&cell_data[record_size_len..record_size_len + 9]);
                //println!("row id: {}", row_id);
                let (record_header_size, record_header_size_len) = decode_varint(
                    &cell_data[record_size_len + rowid_len..record_size_len + rowid_len + 9],
                );
                //println!("record header size: {}", record_header_size);
                // Process header varints up to record_header_size (not the entire payload)
                let mut header_varints = Vec::new();
                let mut record_types = Vec::new();
                let mut header_offset = record_size_len + rowid_len + record_header_size_len;
                let mut field_offset = record_size_len + rowid_len + record_header_size as usize;
                let header_end =
                    header_offset + (record_header_size as usize - record_header_size_len);
                while header_offset < header_end {
                    let (val, len) = decode_varint(&cell_data[header_offset..]);
                    header_varints.push(val);
                    record_types.push((
                        match val {
                            0 => ("NULL", 0),
                            1 => ("i8", 1),
                            2 => ("i16", 2),
                            3 => ("i24", 3),
                            4 => ("i32", 4),
                            5 => ("i48", 6),
                            6 => ("i64", 8),
                            7 => ("f64", 8),
                            8 => ("u8", 0),
                            9 => ("u8", 0),
                            10 => ("UNKNOWN", 0),
                            11 => ("UNKNOWN", 0),
                            12.. if val % 2 == 0 => ("BLOB", (val - 12) / 2),
                            13.. if val % 2 == 1 => ("TEXT", (val - 13) / 2),
                            _ => ("UNKNOWN", 0),
                        },
                        field_offset,
                    ));
                    header_offset += len;
                    field_offset += record_types.last().unwrap().0 .1 as usize;
                }
                //println!("header varints: {:?}", header_varints);
                //println!("record types and offsets: {:?}", record_types);
                table_names.push(
                    str::from_utf8(
                        &cell_data
                            [record_types[1].1..record_types[1].1 + record_types[1].0 .1 as usize],
                    )
                    .unwrap_or("Invalid UTF-8")
                    .to_string(),
                );
            }
            //println!("Table names: {:?}", table_names);
            let tables = table_names.join(" ");
            println!("{}", tables);
        }
        _ => bail!("Missing or invalid command passed: {}", command),
    }

    Ok(())
}

fn decode_varint(data: &[u8]) -> (u64, usize) {
    let mut value: u64 = 0;
    let mut i = 0;
    while i < data.len() && i < 9 {
        value <<= 7;
        value |= (data[i] & 0x7F) as u64;
        if data[i] & 0x80 == 0 {
            return (value, i + 1);
        }
        i += 1;
    }
    (value, i)
}
