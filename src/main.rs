use anyhow::{bail, ensure, Result};
use std::fs::File;
use std::io::{prelude::*, SeekFrom};

fn main() -> Result<()> {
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

            let page_size = u16::from_be_bytes([header[16], header[17]]);
            println!("database page size: {}", page_size);

            file.seek(SeekFrom::Start(100))?;
            let mut page1 = vec![0u8; page_size as usize];
            file.read_exact(&mut page1)?;

            let num_cells = u16::from_be_bytes([page1[3], page1[4]]);

            println!("number of tables: {}", num_cells);
        }

        ".tables" => {
            let mut file = File::open(&args[1])?;
            let mut header = [0; 100];
            file.read_exact(&mut header)?;

            let page_size = u16::from_be_bytes([header[16], header[17]]);

            file.seek(SeekFrom::Start(100))?;

            let mut page1 = vec![0u8; page_size as usize];
            file.read_exact(&mut page1)?;

            let num_cells = u16::from_be_bytes([page1[3], page1[4]]);

            let b_tree_page_type = u8::from_be_bytes([page1[0]]);

            let mut cell_cursor = match b_tree_page_type {
                2 | 5 => 12,
                10 | 13 => 8,
                _ => bail!("Unknown B-tree page type: {}", b_tree_page_type),
            } as usize;

            let mut cell_offset_ptrs: Vec<u16> = vec![];

            for _ in 0..num_cells {
                let offset = u16::from_be_bytes([page1[cell_cursor], page1[cell_cursor + 1]]);
                cell_offset_ptrs.push(offset);
                cell_cursor += 2
            }

            let mut table_names: Vec<String> = vec![];

            for ptr in cell_offset_ptrs {
                let start = ptr.saturating_sub(100) as usize;
                let end = start + 10;

                ensure!(
                    end <= page1.len(),
                    "Cell data out of bounds: start={}, end={}, page1.len()={}",
                    start,
                    end,
                    page1.len()
                );

                let cell_data = &page1[start..];

                let (_record_size, record_size_steps) = decode_varint(&cell_data[0..9]);

                let mut offset = record_size_steps;

                let (_row_id, row_id_steps) = decode_varint(&cell_data[offset..]);
                offset += row_id_steps;

                let (_record_header_size, record_header_size_steps) =
                    decode_varint(&cell_data[offset..]);

                offset += record_header_size_steps;

                let (schema_type, schema_type_steps) = decode_varint(&cell_data[offset..]);
                let _schema_type_size = get_column_size(schema_type);

                offset += schema_type_steps;

                let (schema_name, schema_name_steps) = decode_varint(&cell_data[offset..]);

                offset += schema_name_steps;

                let _schema_name_size = get_column_size(schema_name);

                let (schema_tbl_name, schema_tbl_name_steps) = decode_varint(&cell_data[offset..]);

                offset += schema_tbl_name_steps;

                let _schema_tbl_size = get_column_size(schema_tbl_name);

                let (_schema_tbl_rootpage, schema_tbl_rootpage_steps) =
                    decode_varint(&cell_data[offset..]);

                offset += schema_tbl_rootpage_steps;

                let (schema_tbl_sql, schema_tbl_sql_steps) = decode_varint(&cell_data[offset..]);
                let _schema_tbl_sql_size = get_column_size(schema_tbl_sql);

                offset += schema_tbl_sql_steps;

                // Extract the record body fields as per the serial types and sizes
                let mut body_offset = offset;

                // Extract sqlite_schema.type
                let type_bytes = &cell_data[body_offset..body_offset + _schema_type_size];
                let schema_type_str = String::from_utf8_lossy(type_bytes);
                body_offset += _schema_type_size;

                // Extract sqlite_schema.name
                let name_bytes = &cell_data[body_offset..body_offset + _schema_name_size];
                let schema_name_str = String::from_utf8_lossy(name_bytes);
                body_offset += _schema_name_size;

                // Extract sqlite_schema.tbl_name
                let tbl_name_bytes = &cell_data[body_offset..body_offset + _schema_tbl_size];
                let schema_tbl_name_str = String::from_utf8_lossy(tbl_name_bytes);
                body_offset += _schema_tbl_size;

                table_names.push(schema_tbl_name_str.to_string());
            }
            for table_name in &table_names {
                println!("{}", table_name);
            }
        }

        _ => bail!("Missing or invalid command passed: {}", command),
    }

    Ok(())
}
fn decode_varint(data: &[u8]) -> (u64, usize) {
    let mut value = 0u64;
    let mut i = 0;
    while i < data.len() && i < 9 {
        if i == 8 {
            value = (value << 8) | data[i] as u64;
            return (value, i + 1);
        } else {
            value = (value << 7) | (data[i] & 0x7F) as u64;
            if (data[i] & 0x80) == 0 {
                return (value, i + 1);
            }
        }
        i += 1;
    }
    (value, i)
}

fn get_column_size(serial_type: u64) -> usize {
    match serial_type {
        0 => 0,
        1 => 1,
        2 => 2,
        3 => 3,
        4 => 4,
        5 => 6,
        6 => 8,
        7 => 8,
        8 | 9 => 0,
        12 => 0,
        n if n >= 13 => ((n - 13) / 2) as usize,
        _ => panic!("Unknown serial type {}", serial_type),
    }
}
