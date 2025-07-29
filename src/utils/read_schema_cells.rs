use std::fs::File;

use anyhow::Result;
use sqlparser::ast::DataType;

use crate::{cell_structs::leaf_node_cell::LeafNodeCell, structs::table::Table};

pub fn read_schema_cells<'a>(
    page: &'a [u8],
    table: &'a Table,
    file: &mut File,
) -> Result<Vec<LeafNodeCell>> {
    table
        .cell_pointers
        .iter()
        .map(|&ptr| {
            let start = ptr.saturating_sub(100) as usize;
            let cell_data = &page[start..];
            LeafNodeCell::from_bytes(
                cell_data,
                &vec![
                    ("type".to_string(), DataType::Text, vec![]),
                    ("name".to_string(), DataType::Text, vec![]),
                    ("tbl_name".to_string(), DataType::Text, vec![]),
                    ("rootpage".to_string(), DataType::Integer(None), vec![]),
                    ("sql".to_string(), DataType::Text, vec![]),
                ],
                None,
                file,
            )?
            .ok_or_else(|| anyhow::anyhow!("Failed to parse sql_schema"))
        })
        .collect()
}
