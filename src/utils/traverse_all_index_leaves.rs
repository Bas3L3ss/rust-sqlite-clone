use crate::{
    cell_structs::interior_index_cell::InteriorIndexCell,
    structs::{b_tree::BTreePageType, table::Table},
};
use anyhow::{bail, Result};
use memmap2::Mmap;

pub fn traverse_all_index_leaves(
    page_num: u64,
    file_map: &Mmap,
    page_size: &u16,
    row_ids: &mut Vec<u64>,
    value: &String,
) -> Result<Vec<Table>> {
    if page_num == 0 {
        bail!("Invalid page number: 0");
    }

    let offset = (page_num - 1) * (*page_size as u64);
    let start = offset as usize;
    let end = start + (*page_size as usize);
    if end > file_map.len() {
        bail!("Page offset {} out of bounds for mmap", offset);
    }
    let page_buf = &file_map[start..end];

    let table = Table::from_bytes(&page_buf, page_num);

    match table.page_type {
        BTreePageType::LeafIndex => Ok(vec![table]),
        BTreePageType::InteriorIndex => {
            let mut all_tables = Vec::new();

            for &ptr in &table.cell_pointers {
                let start = ptr as usize;
                if start >= page_buf.len() {
                    bail!("Cell pointer {} out of bounds for interior index page", ptr);
                }
                let cell = InteriorIndexCell::from_bytes(&page_buf[start..])?;
                let mut sub_tables = traverse_all_index_leaves(
                    cell.left_child_ptr as u64,
                    file_map,
                    page_size,
                    row_ids,
                    value,
                )?;
                all_tables.append(&mut sub_tables);
                if *value == cell.value {
                    row_ids.push(cell.rowid);
                }
            }

            if let Some(right_ptr) = table.right_most_pointer {
                let mut right_tables = traverse_all_index_leaves(
                    right_ptr as u64,
                    file_map,
                    page_size,
                    row_ids,
                    value,
                )?;
                all_tables.append(&mut right_tables);
            }

            Ok(all_tables)
        }
        _ => bail!("Unsupported b-tree page type for index traversal"),
    }
}
