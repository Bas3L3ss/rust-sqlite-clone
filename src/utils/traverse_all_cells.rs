use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
};

use anyhow::{bail, Result};

use crate::{
    cell_structs::interior_node_cell::InteriorNodeCell,
    structs::{b_tree::BTreePageType, table::Table},
};

pub fn traverse_all_cells(page_num: u64, file: &mut File, page_size: &u16) -> Result<Vec<Table>> {
    if page_num == 0 {
        bail!("Invalid page number: 0");
    }

    let offset = (page_num - 1) * (*page_size as u64);
    file.seek(SeekFrom::Start(offset))?;
    let mut page_buf = vec![0u8; *page_size as usize];
    file.read_exact(&mut page_buf)?;

    let table = Table::from_bytes(&page_buf, page_num);

    match table.page_type {
        BTreePageType::LeafTable => Ok(vec![table]),
        BTreePageType::InteriorTable => {
            let mut all_tables = Vec::new();

            for &ptr in &table.cell_pointers {
                let start = ptr as usize;
                let cell = InteriorNodeCell::from_bytes(&page_buf[start..])?;
                let mut sub_tables =
                    traverse_all_cells(cell.left_child_ptr as u64, file, page_size)?;
                all_tables.append(&mut sub_tables);
            }

            if let Some(right_ptr) = table.right_most_pointer {
                let mut right_tables = traverse_all_cells(right_ptr as u64, file, page_size)?;
                all_tables.append(&mut right_tables);
            }

            Ok(all_tables)
        }
        _ => bail!("Unsupported b-tree page type"),
    }
}
