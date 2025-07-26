use std::{any::Any, collections::HashMap};

use crate::{
    query_structs::select_query::SelectQuery,
    structs::offset_cursor::OffsetCursor,
    utils::{get_column_size::get_column_size, get_dynamic_value::get_dynamic_value},
};
use anyhow::{bail, Result};
use sqlparser::ast::{DataType, Expr, SelectItem};

#[derive(Debug)]
pub struct DataCell {
    pub row_id: u64,
    pub record_size: u64,
    pub record_header_size: u64,
    pub cols: HashMap<String, usize>,
    pub body: Vec<(DataType, Box<dyn Any>)>,
}

impl DataCell {
    pub fn from_bytes(
        cell_data: &[u8],
        columns: &Vec<(String, DataType)>,
        query_struct: Option<SelectQuery>,
    ) -> Result<Self> {
        let mut cursor = OffsetCursor::new(cell_data);

        let (record_size, _) = cursor.decode_varint();
        let (row_id, _) = cursor.decode_varint();
        let (record_header_size, _) = cursor.decode_varint();

        let cols_size = Self::get_column_sizes(&mut cursor, columns)?;

        let mut cols: HashMap<String, usize> = HashMap::with_capacity(columns.len());
        let mut body: Vec<(DataType, Box<dyn Any>)> = Vec::with_capacity(columns.len());

        let mut body_cursor = OffsetCursor::new(&cell_data[cursor.pos..]);

        if let Some(query) = &query_struct {
            let col_name_to_idx: HashMap<&str, (usize, &DataType)> = columns
                .iter()
                .enumerate()
                .map(|(i, (name, dtype))| (name.as_str(), (i, dtype)))
                .collect();

            let projected_order =
                Self::build_projected_order(&query.columns, &col_name_to_idx, columns)?;

            let all_col_values = Self::collect_all_col_values(&cols_size, columns, &body_cursor)?;

            let (projected_body, projected_cols) = Self::build_projected_body_and_cols(
                &projected_order,
                &all_col_values,
                record_size,
                row_id,
                record_header_size,
            )?;

            Ok(DataCell {
                cols: projected_cols,
                record_header_size,
                record_size,
                row_id,
                body: projected_body,
            })
        } else {
            for (i, size) in cols_size.iter().enumerate() {
                let col_type = &columns[i].1;
                let value = get_data(col_type, &body_cursor, *size)?;
                body.push((col_type.clone(), value));
                body_cursor.advance(*size);
                cols.insert(columns[i].0.clone(), i);
            }

            Ok(DataCell {
                cols,
                record_header_size,
                record_size,
                row_id,
                body,
            })
        }
    }

    fn get_column_sizes(
        cursor: &mut OffsetCursor,
        columns: &Vec<(String, DataType)>,
    ) -> Result<Vec<usize>> {
        let mut sizes = Vec::with_capacity(columns.len());
        for _ in 0..columns.len() {
            let (col, _) = cursor.decode_varint();
            let size = get_column_size(col)?;
            sizes.push(size);
        }
        Ok(sizes)
    }

    fn build_projected_order(
        select_items: &[SelectItem],
        col_name_to_idx: &HashMap<&str, (usize, &DataType)>,
        columns: &Vec<(String, DataType)>,
    ) -> Result<Vec<(Option<usize>, DataType, String)>> {
        let mut projected_order = Vec::new();
        for select_item in select_items {
            match select_item {
                SelectItem::UnnamedExpr(expr) => {
                    if let Expr::Identifier(ident) = expr {
                        Self::push_projected_column(
                            &mut projected_order,
                            ident.value.as_str(),
                            ident.value.clone(),
                            col_name_to_idx,
                        )?;
                    }
                }
                SelectItem::ExprWithAlias { expr, alias } => {
                    if let Expr::Identifier(ident) = expr {
                        Self::push_projected_column(
                            &mut projected_order,
                            ident.value.as_str(),
                            alias.value.clone(),
                            col_name_to_idx,
                        )?;
                    }
                }
                SelectItem::Wildcard(_) => {
                    for (i, (name, dtype)) in columns.iter().enumerate() {
                        projected_order.push((Some(i), dtype.clone(), name.clone()));
                    }
                }
                other => bail!("Unsupported Select query {other:?}"),
            }
        }
        Ok(projected_order)
    }

    fn push_projected_column(
        projected_order: &mut Vec<(Option<usize>, DataType, String)>,
        col_name: &str,
        out_name: String,
        col_name_to_idx: &HashMap<&str, (usize, &DataType)>,
    ) -> Result<()> {
        match col_name {
            "record_size" => {
                projected_order.push((None, DataType::Integer(None), out_name));
                Ok(())
            }
            "rowid" => {
                projected_order.push((None, DataType::Integer(None), out_name));
                Ok(())
            }
            "record_header_size" => {
                projected_order.push((None, DataType::Integer(None), out_name));
                Ok(())
            }
            _ => {
                if let Some((idx, dtype)) = col_name_to_idx.get(col_name) {
                    projected_order.push((Some(*idx), (*dtype).clone(), out_name));
                    Ok(())
                } else {
                    bail!("Unknown column name: {}", col_name)
                }
            }
        }
    }

    fn collect_all_col_values(
        cols_size: &Vec<usize>,
        columns: &Vec<(String, DataType)>,
        body_cursor: &OffsetCursor,
    ) -> Result<Vec<(DataType, Box<dyn Any>)>> {
        let mut all_col_values = Vec::with_capacity(columns.len());
        let mut tmp_body_cursor = body_cursor.clone();
        for (i, size) in cols_size.iter().enumerate() {
            let col_type = &columns[i].1;
            let value = get_data(col_type, &tmp_body_cursor, *size)?;
            all_col_values.push((col_type.clone(), value));
            tmp_body_cursor.advance(*size);
        }
        Ok(all_col_values)
    }

    fn build_projected_body_and_cols(
        projected_order: &Vec<(Option<usize>, DataType, String)>,
        all_col_values: &Vec<(DataType, Box<dyn Any>)>,
        record_size: u64,
        row_id: u64,
        record_header_size: u64,
    ) -> Result<(Vec<(DataType, Box<dyn Any>)>, HashMap<String, usize>)> {
        let mut projected_body = Vec::with_capacity(projected_order.len());
        let mut projected_cols = HashMap::with_capacity(projected_order.len());

        for (idx, dtype, name) in projected_order {
            let value: Box<dyn Any> = match idx {
                None => {
                    // Special columns
                    match name.as_str() {
                        "record_size" => Box::new(record_size),
                        "rowid" => Box::new(row_id),
                        "record_header_size" => Box::new(record_header_size),
                        _ => bail!("Unknown special column: {}", name),
                    }
                }
                Some(i) => {
                    let (ref dtype, ref boxed_val) = all_col_values[*i];
                    Self::clone_boxed_value(dtype, boxed_val)?
                }
            };
            projected_cols.insert(name.clone(), projected_body.len());
            projected_body.push((dtype.clone(), value));
        }
        Ok((projected_body, projected_cols))
    }

    fn clone_boxed_value(dtype: &DataType, boxed_val: &Box<dyn Any>) -> Result<Box<dyn Any>> {
        match dtype {
            DataType::Text => {
                let s: String = get_dynamic_value(boxed_val);
                Ok(Box::new(s.clone()))
            }
            DataType::Integer(_) => {
                let n: u64 = get_dynamic_value(boxed_val);
                Ok(Box::new(n))
            }
            _ => bail!(
                "Unsupported data type for cloning in DataCell::from_bytes: {:?}",
                dtype
            ),
        }
    }
}

fn get_data(col_type: &DataType, body_cursor: &OffsetCursor, size: usize) -> Result<Box<dyn Any>> {
    match col_type {
        DataType::Text => {
            let s = String::from_utf8_lossy(body_cursor.slice(size)).to_string();
            Ok(Box::new(s))
        }
        DataType::Integer(_) => {
            let int_val = body_cursor
                .slice(size)
                .iter()
                .fold(0u64, |acc, &b| (acc << 8) | b as u64);
            Ok(Box::new(int_val))
        }
        _ => bail!(
            "Unsupported data type in DataCell::from_bytes: {:?}",
            col_type
        ),
    }
}
