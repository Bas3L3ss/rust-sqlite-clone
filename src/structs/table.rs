use crate::{
    cell_structs::leaf_table_cell::LeafTableCell,
    query_structs::select_query::SelectQuery,
    structs::b_tree::BTreePageType,
    utils::{
        parse_create_sql_to_columns::ColumnDefs,
        traverse_all_tables::{traverse_all_tables, traverse_all_tables_with_index},
    },
};
use anyhow::{bail, Result};
use memmap2::Mmap;

#[derive(Debug)]
pub struct Table {
    pub page_type: BTreePageType,
    pub first_freeblock_offset: u16,
    pub num_cells: u16,
    pub cell_content_area_offset: u16,
    pub num_fragmented_free_bytes: u8,
    pub right_most_pointer: Option<u32>,
    pub cell_pointers: Vec<u16>,
    pub rootpage_ptr: u64,
}

impl Table {
    pub fn from_bytes(data: &[u8], rootpage_ptr: u64) -> Self {
        let page_type = BTreePageType::from_byte(data[0]).unwrap_or(BTreePageType::LeafTable);

        let first_freeblock_offset = u16::from_be_bytes([data[1], data[2]]);
        let num_cells = u16::from_be_bytes([data[3], data[4]]);
        let cell_content_area_offset = u16::from_be_bytes([data[5], data[6]]);
        let num_fragmented_free_bytes = data[7];

        let right_most_pointer = match page_type {
            BTreePageType::InteriorIndex | BTreePageType::InteriorTable => {
                Some(u32::from_be_bytes([data[8], data[9], data[10], data[11]]))
            }
            _ => None,
        };

        // Cell pointer array offset
        let mut cell_cursor = page_type.cell_pointer_offset();

        // Parse cell pointers
        let mut cell_pointers = Vec::with_capacity(num_cells as usize);
        for _ in 0..num_cells {
            let offset = u16::from_be_bytes([data[cell_cursor], data[cell_cursor + 1]]);
            cell_pointers.push(offset);
            cell_cursor += 2;
        }

        Table {
            page_type,
            first_freeblock_offset,
            num_cells,
            cell_content_area_offset,
            num_fragmented_free_bytes,
            right_most_pointer,
            cell_pointers,
            rootpage_ptr,
        }
    }

    pub fn full_row_scan(
        &self,
        file_map: &Mmap,
        page_buf: &[u8],
        cols: &ColumnDefs,
        data_cells: &mut Vec<LeafTableCell>,
        page_size: u16,
        query_struct: SelectQuery,
    ) -> Result<()> {
        match self.page_type {
            BTreePageType::LeafTable => {
                for &ptr in &self.cell_pointers {
                    let start = ptr as usize;
                    if start >= page_buf.len() {
                        bail!("Cell pointer {} out of bounds for leaf page", ptr);
                    }
                    let cell = LeafTableCell::from_bytes(
                        &page_buf[start..],
                        &cols,
                        Some(query_struct.clone()),
                        file_map,
                        &vec![],
                    )?;
                    if let Some(cell) = cell {
                        data_cells.push(cell);
                    }
                }
            }
            BTreePageType::InteriorTable => {
                let leaf_tables = traverse_all_tables(self.rootpage_ptr, file_map, &page_size)?;

                for leaf_table in &leaf_tables {
                    let offset = (leaf_table.rootpage_ptr - 1) * page_size as u64;
                    let start = offset as usize;
                    let end = start + page_size as usize;
                    if end > file_map.len() {
                        bail!("Leaf page offset {} out of bounds for mmap", offset);
                    }
                    let leaf_page = &file_map[start..end];

                    for &ptr in &leaf_table.cell_pointers {
                        let start = ptr as usize;
                        if start >= leaf_page.len() {
                            bail!("Cell pointer {} out of bounds for leaf page", ptr);
                        }
                        let cell = LeafTableCell::from_bytes(
                            &leaf_page[start..],
                            &cols,
                            Some(query_struct.clone()),
                            file_map,
                            &vec![],
                        )?;
                        if let Some(cell) = cell {
                            data_cells.push(cell);
                        }
                    }
                }
            }
            _ => bail!("Unsupported b-table type"),
        }

        Ok(())
    }

    pub fn index_scan(
        &self,
        file_map: &Mmap,
        page_buf: &[u8],
        cols: &ColumnDefs,
        data_cells: &mut Vec<LeafTableCell>,
        page_size: u16,
        query_struct: SelectQuery,
        target_rowids: Vec<u64>,
    ) -> Result<()> {
        match self.page_type {
            BTreePageType::LeafTable => {
                for &ptr in &self.cell_pointers {
                    let start = ptr as usize;
                    if start >= page_buf.len() {
                        bail!("Cell pointer {} out of bounds for leaf page", ptr);
                    }
                    let cell = LeafTableCell::from_bytes(
                        &page_buf[start..],
                        &cols,
                        Some(query_struct.clone()),
                        file_map,
                        &target_rowids,
                    )?;
                    if let Some(cell) = cell {
                        data_cells.push(cell);
                    }
                }
            }
            BTreePageType::InteriorTable => {
                let leaf_tables = traverse_all_tables_with_index(
                    self.rootpage_ptr,
                    file_map,
                    &page_size,
                    &target_rowids,
                )?;

                for leaf_table in &leaf_tables {
                    let offset = (leaf_table.rootpage_ptr - 1) * page_size as u64;
                    let start = offset as usize;
                    let end = start + page_size as usize;
                    if end > file_map.len() {
                        bail!("Leaf page offset {} out of bounds for mmap", offset);
                    }
                    let leaf_page = &file_map[start..end];

                    for &ptr in &leaf_table.cell_pointers {
                        let start = ptr as usize;
                        if start >= leaf_page.len() {
                            bail!("Cell pointer {} out of bounds for leaf page", ptr);
                        }
                        let cell = LeafTableCell::from_bytes(
                            &leaf_page[start..],
                            &cols,
                            Some(query_struct.clone()),
                            file_map,
                            &target_rowids,
                        )?;
                        if let Some(cell) = cell {
                            data_cells.push(cell);
                        }
                    }
                }
            }
            _ => bail!("Unsupported b-table type"),
        }

        Ok(())
    }
}
