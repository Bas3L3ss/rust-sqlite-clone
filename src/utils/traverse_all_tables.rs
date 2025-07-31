use crate::{
    cell_structs::interior_table_cell::InteriorTableCell,
    structs::{b_tree::BTreePageType, table::Table},
};
use anyhow::{bail, Result};
use memmap2::Mmap;

/// Get a page buffer from the mmap, given a 1-based page number and page size.
/// Returns a slice of the mmap corresponding to the page.
fn get_page_buf<'a>(page_num: u64, file_map: &'a Mmap, page_size: &u16) -> Result<&'a [u8]> {
    if page_num == 0 {
        bail!("Invalid page number: 0");
    }
    let offset = (page_num - 1) * (*page_size as u64);
    let start = offset as usize;
    let end = start + (*page_size as usize);
    if end > file_map.len() {
        bail!("Page offset {} out of bounds for mmap", offset);
    }
    Ok(&file_map[start..end])
}

pub fn traverse_all_tables(page_num: u64, file_map: &Mmap, page_size: &u16) -> Result<Vec<Table>> {
    if page_num == 0 {
        bail!("Invalid page number: 0");
    }

    let page_buf = get_page_buf(page_num, file_map, page_size)?;
    let table = Table::from_bytes(&page_buf, page_num);

    match table.page_type {
        BTreePageType::LeafTable => Ok(vec![table]),
        BTreePageType::InteriorTable => {
            let mut all_tables = Vec::with_capacity(table.cell_pointers.len() + 1);

            for &ptr in &table.cell_pointers {
                let start = ptr as usize;
                let cell = InteriorTableCell::from_bytes(&page_buf[start..])?;
                all_tables.extend(traverse_all_tables(
                    cell.left_child_ptr as u64,
                    file_map,
                    page_size,
                )?);
            }

            if let Some(right_ptr) = table.right_most_pointer {
                all_tables.extend(traverse_all_tables(right_ptr as u64, file_map, page_size)?);
            }

            Ok(all_tables)
        }
        _ => bail!("Unsupported b-tree page type"),
    }
}

pub fn traverse_all_tables_with_index(
    page_num: u64,
    file_map: &Mmap,
    page_size: &u16,
    rowids: &Vec<u64>,
) -> Result<Vec<Table>> {
    if page_num == 0 {
        bail!("Invalid page number: 0");
    }

    let page_buf = get_page_buf(page_num, file_map, page_size)?;
    let table = Table::from_bytes(&page_buf, page_num);

    match table.page_type {
        BTreePageType::LeafTable => Ok(vec![table]),

        BTreePageType::InteriorTable => {
            let mut all_tables = Vec::new();

            let mut interior_cells = Vec::with_capacity(table.cell_pointers.len());
            for &ptr in &table.cell_pointers {
                let start = ptr as usize;
                let cell = InteriorTableCell::from_bytes(&page_buf[start..])?;
                interior_cells.push((cell.row_id, cell.left_child_ptr));
            }

            let rowid_slice = rowids.as_slice();
            let mut i = 0;
            let len = rowid_slice.len();

            // For each interior cell, bucket rowids < key to left child
            for (key, child_ptr) in &interior_cells {
                let start_i = i;
                while i < len && rowid_slice[i] < *key {
                    i += 1;
                }
                if i > start_i {
                    let sub_rowids = &rowid_slice[start_i..i];
                    if !sub_rowids.is_empty() {
                        all_tables.extend(traverse_all_tables_with_index(
                            *child_ptr as u64,
                            file_map,
                            page_size,
                            &sub_rowids.to_vec(),
                        )?);
                    }
                }
            }

            if i < len {
                if let Some(right_ptr) = table.right_most_pointer {
                    let sub_rowids = &rowid_slice[i..];
                    if !sub_rowids.is_empty() {
                        all_tables.extend(traverse_all_tables_with_index(
                            right_ptr as u64,
                            file_map,
                            page_size,
                            &sub_rowids.to_vec(),
                        )?);
                    }
                }
            }

            Ok(all_tables)
        }

        _ => bail!("Unsupported b-tree page type"),
    }
}
