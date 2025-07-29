use crate::{
    helper_structs::select_column_helper::SelectColumnHelper,
    query_structs::select_query::SelectQuery,
    structs::{offset_cursor::OffsetCursor, where_evaluator::WhereEvaluator},
    utils::{get_column_size::get_column_size, parse_create_sql_to_columns::ColumnDefs},
};
use anyhow::{bail, Ok, Result};
use sqlparser::ast::{ColumnOption, DataType};
use std::{any::Any, collections::HashMap};

#[derive(Debug)]
pub struct LeafNodeCell {
    pub row_id: u64,
    pub record_size: u64,
    pub record_header_size: u64,
    pub cols: HashMap<String, usize>,
    pub body: Vec<(DataType, Box<dyn Any>)>,
}

impl LeafNodeCell {
    pub fn from_bytes(
        cell_data: &[u8],
        columns: &ColumnDefs,
        query_struct: Option<SelectQuery>,
    ) -> Result<Option<Self>> {
        let mut cursor = OffsetCursor::new(cell_data);

        let (record_size, _) = cursor.decode_varint()?;
        let (row_id, _) = cursor.decode_varint()?;
        let (record_header_size, _) = cursor.decode_varint()?;

        let cols_size = Self::get_column_sizes(&mut cursor, columns)?;

        let mut cols = HashMap::with_capacity(columns.len() + 1);
        let mut body = Vec::with_capacity(columns.len() + 1);
        let mut body_cursor = OffsetCursor::new(&cell_data[cursor.pos..]);
        if let Some(query) = &query_struct {
            let (has_wildcard, selected_col_names, wants_rowid) =
                SelectColumnHelper::extract_select_columns(query)?;

            for name in &selected_col_names {
                if name != "*" && !columns.iter().any(|(col, _, _)| col == name) {
                    bail!("Column '{}' not found in table columns", name);
                }
            }

            let mut ptr = 0;
            for (i, size) in cols_size.iter().enumerate() {
                let col_name = &columns[i].0;
                let col_type = &columns[i].1;
                let col_def_options = &columns[i].2;

                if has_wildcard || selected_col_names.contains(col_name) {
                    let is_primary_key = col_def_options.iter().any(|opt| {
                        matches!(
                            &opt.option,
                            ColumnOption::Unique {
                                is_primary: true,
                                ..
                            }
                        )
                    });

                    let use_rowid = is_primary_key
                        && matches!(col_type, DataType::Int(_) | DataType::Integer(_));

                    if use_rowid {
                        body.push((col_type.clone(), Box::new(row_id) as Box<dyn Any>));
                        cols.insert(col_name.clone(), ptr);
                    } else {
                        let value = Self::get_data(col_type, &body_cursor, *size)?;
                        body.push((col_type.clone(), value));
                        cols.insert(col_name.clone(), ptr);
                    }
                    ptr += 1;
                }
                body_cursor.advance(*size)?;
            }

            if wants_rowid && !cols.contains_key("rowid") {
                body.push((DataType::Integer(None), Box::new(row_id)));
                cols.insert("rowid".to_string(), ptr);
            }

            if let Some(expr) = &query.where_clause {
                if !WhereEvaluator::validate_where(&expr, &body, &cols)? {
                    return Ok(None);
                }
            }

            Ok(Some(LeafNodeCell {
                row_id,
                record_size,
                record_header_size,
                cols,
                body,
            }))
        } else {
            for (i, size) in cols_size.iter().enumerate() {
                let col_type = &columns[i].1;
                let value = Self::get_data(col_type, &body_cursor, *size)?;
                body.push((col_type.clone(), value));
                body_cursor.advance(*size)?;
                cols.insert(columns[i].0.clone(), i);
            }

            Ok(Some(LeafNodeCell {
                cols,
                record_header_size,
                record_size,
                row_id,
                body,
            }))
        }
    }

    fn get_column_sizes(cursor: &mut OffsetCursor, columns: &ColumnDefs) -> Result<Vec<usize>> {
        let mut sizes = Vec::with_capacity(columns.len());
        for _ in 0..columns.len() {
            let (col, _) = cursor.decode_varint()?;
            sizes.push(get_column_size(col)?);
        }
        Ok(sizes)
    }

    fn get_data(
        col_type: &DataType,
        body_cursor: &OffsetCursor,
        size: usize,
    ) -> Result<Box<dyn Any>> {
        match col_type {
            DataType::Text => {
                let s = String::from_utf8_lossy(body_cursor.slice(size)?).to_string();
                Ok(Box::new(s))
            }
            DataType::Integer(_) => {
                let int_val = body_cursor
                    .slice(size)?
                    .iter()
                    .fold(0u64, |acc, &b| (acc << 8) | b as u64);
                Ok(Box::new(int_val))
            }
            _ => bail!(
                "Unsupported data type in LeafNodeCell::from_bytes: {:?}",
                col_type
            ),
        }
    }
}
