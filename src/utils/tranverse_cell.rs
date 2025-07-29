use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
};

use anyhow::{bail, Result};

use crate::structs::{b_tree::BTreePageType, table::Table};

pub fn tranverse_cell(left_child_page_num: u64, file: &mut File, page_size: &u16) -> Result<Table> {
    if left_child_page_num == 0 {
        bail!("Invalid left child pointer: 0");
    }
    let offset = (left_child_page_num as u64 - 1) * (*page_size as u64);
    file.seek(SeekFrom::Start(offset))?;
    let mut page_buf = vec![0u8; *page_size as usize];
    file.read_exact(&mut page_buf)?;

    let table = Table::from_bytes(&page_buf, left_child_page_num);

    match table.page_type {
        BTreePageType::LeafTable => {
            // Found a leaf table page, return it.
            Ok(table)
        }
        BTreePageType::InteriorTable => {
            // Recursively traverse the first cell pointer in this interior table.
            if let Some(&ptr) = table.cell_pointers.first() {
                let start = ptr as usize;
                // Parse the next interior node cell from the page.
                let cell = crate::cell_structs::interior_node_cell::InteriorNodeCell::from_bytes(
                    &page_buf[start..],
                )?;
                tranverse_cell(cell.left_child_ptr as u64, file, page_size)
            } else {
                bail!("No cell pointers found in interior table page");
            }
        }
        _ => {
            bail!("Unsupported b-table type: not a table page")
        }
    }
}
