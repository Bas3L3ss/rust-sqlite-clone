use std::{any::Any, collections::HashMap};

use crate::{
    query_structs::select_query::SelectQuery,
    structs::offset_cursor::OffsetCursor,
    utils::{get_column_size::get_column_size, get_supported_function::get_supported_func},
};
use anyhow::{bail, Ok, Result};
use sqlparser::ast::{DataType, Expr, FunctionArguments, SelectItem};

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
        columns: &[(String, DataType)],
        query_struct: Option<SelectQuery>,
    ) -> Result<Self> {
        let mut cursor = OffsetCursor::new(cell_data);

        let (record_size, _) = cursor.decode_varint();
        let (row_id, _) = cursor.decode_varint();
        let (record_header_size, _) = cursor.decode_varint();

        let cols_size = Self::get_column_sizes(&mut cursor, columns)?;

        let mut cols = HashMap::with_capacity(columns.len() + 1);
        let mut body = Vec::with_capacity(columns.len() + 1);
        let mut body_cursor = OffsetCursor::new(&cell_data[cursor.pos..]);

        if let Some(query) = &query_struct {
            let (has_wildcard, selected_col_names, wants_rowid) =
                Self::extract_select_columns(query)?;

            for name in &selected_col_names {
                if name != "*" && !columns.iter().any(|(col, _)| col == name) {
                    bail!("Column '{}' not found in table columns", name);
                }
            }

            let mut ptr = 0;
            for (i, size) in cols_size.iter().enumerate() {
                let col_name = &columns[i].0;
                let col_type = &columns[i].1;
                if has_wildcard || selected_col_names.contains(col_name) {
                    let value = Self::get_data(col_type, &body_cursor, *size)?;
                    body.push((col_type.clone(), value));
                    cols.insert(col_name.clone(), ptr);
                    ptr += 1;
                }
                body_cursor.advance(*size);
            }

            if (has_wildcard || wants_rowid) && !cols.contains_key("rowid") {
                body.push((DataType::Integer(None), Box::new(row_id)));
                cols.insert("rowid".to_string(), ptr);
            }

            Ok(DataCell {
                row_id,
                record_size,
                record_header_size,
                cols,
                body,
            })
        } else {
            for (i, size) in cols_size.iter().enumerate() {
                let col_type = &columns[i].1;
                let value = Self::get_data(col_type, &body_cursor, *size)?;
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
        columns: &[(String, DataType)],
    ) -> Result<Vec<usize>> {
        let mut sizes = Vec::with_capacity(columns.len());
        for _ in 0..columns.len() {
            let (col, _) = cursor.decode_varint();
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

    fn extract_select_columns(query: &SelectQuery) -> Result<(bool, Vec<String>, bool)> {
        let mut has_wildcard = false;
        let mut selected_col_names = Vec::new();
        let mut wants_rowid = false;

        fn extract_columns_from_expr(
            expr: &Expr,
            col_names: &mut Vec<String>,
            wants_rowid: &mut bool,
        ) -> Result<()> {
            use sqlparser::ast::Expr::*;
            match expr {
                Identifier(ident) => {
                    if ident.value.eq_ignore_ascii_case("rowid") {
                        *wants_rowid = true;
                    } else {
                        if !col_names.contains(&ident.value) {
                            col_names.push(ident.value.clone());
                        }
                    }
                    Ok(())
                }
                CompoundIdentifier(idents) => {
                    if let Some(last) = idents.last() {
                        if last.value.eq_ignore_ascii_case("rowid") {
                            *wants_rowid = true;
                        } else {
                            if !col_names.contains(&last.value) {
                                col_names.push(last.value.clone());
                            }
                        }
                    }
                    Ok(())
                }
                BinaryOp { left, right, .. } => {
                    extract_columns_from_expr(left, col_names, wants_rowid)?;
                    extract_columns_from_expr(right, col_names, wants_rowid)?;
                    Ok(())
                }
                Like { expr, pattern, .. } => {
                    extract_columns_from_expr(expr, col_names, wants_rowid)?;
                    extract_columns_from_expr(pattern, col_names, wants_rowid)?;
                    Ok(())
                }
                IsNull(expr) | IsNotNull(expr) => {
                    extract_columns_from_expr(expr, col_names, wants_rowid)?;
                    Ok(())
                }
                Between {
                    expr, low, high, ..
                } => {
                    extract_columns_from_expr(expr, col_names, wants_rowid)?;
                    extract_columns_from_expr(low, col_names, wants_rowid)?;
                    extract_columns_from_expr(high, col_names, wants_rowid)?;
                    Ok(())
                }
                InList { expr, list, .. } => {
                    extract_columns_from_expr(expr, col_names, wants_rowid)?;
                    for item in list {
                        extract_columns_from_expr(item, col_names, wants_rowid)?;
                    }
                    Ok(())
                }

                Nested(e) => {
                    extract_columns_from_expr(e, col_names, wants_rowid)?;
                    Ok(())
                }
                Value(_val) => Ok(()),

                other => {
                    bail!("Unsupported expression {other:#?}")
                }
            }
        }

        for item in &query.columns {
            match item {
                SelectItem::Wildcard(_) => {
                    if query.columns.len() != 1 {
                        bail!("Wildcard '*' must be the only column in the select list.");
                    }
                    has_wildcard = true;
                    break;
                }
                SelectItem::UnnamedExpr(Expr::Wildcard(_)) => {
                    has_wildcard = true;
                    break;
                }
                SelectItem::UnnamedExpr(Expr::Identifier(ident)) => {
                    if ident.value.eq_ignore_ascii_case("rowid") {
                        wants_rowid = true;
                    } else {
                        selected_col_names.push(ident.value.clone());
                    }
                }
                SelectItem::UnnamedExpr(expr) => {
                    if let Expr::Identifier(ident) = expr {
                        if ident.value.eq_ignore_ascii_case("rowid") {
                            wants_rowid = true;
                        } else {
                            selected_col_names.push(ident.value.clone());
                        }
                    } else if let Expr::Function(f) = expr {
                        let func_name = f.name.to_string().to_lowercase();
                        if get_supported_func(&func_name) {
                            if let FunctionArguments::List(args) = &f.args {
                                for arg in &args.args {
                                    let arg_str = arg.to_string();
                                    if arg_str == "*" {
                                        has_wildcard = true;
                                    } else if arg_str.eq_ignore_ascii_case("rowid") {
                                        wants_rowid = true;
                                    } else {
                                        selected_col_names.push(arg_str);
                                    }
                                }
                            }
                        } else {
                            bail!("Unsupported function: {}", func_name);
                        }
                    } else {
                        let expr_str = expr.to_string();
                        if expr_str.eq_ignore_ascii_case("rowid") {
                            wants_rowid = true;
                        } else {
                            selected_col_names.push(expr_str);
                        }
                    }
                }
                SelectItem::ExprWithAlias { expr, alias } => {
                    if let Expr::Identifier(ident) = expr {
                        if ident.value.eq_ignore_ascii_case("rowid") {
                            wants_rowid = true;
                        } else {
                            selected_col_names.push(alias.value.clone());
                        }
                    }
                }
                other => {
                    bail!("Unsupported select type {other}")
                }
            }
        }

        if let Some(expr) = &query.where_clause {
            extract_columns_from_expr(expr, &mut selected_col_names, &mut wants_rowid)?;
        }

        Ok((has_wildcard, selected_col_names, wants_rowid))
    }
}
