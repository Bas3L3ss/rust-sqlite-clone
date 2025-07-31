use crate::{
    cell_structs::{
        interior_index_cell::InteriorIndexCell, leaf_index_cell::LeafIndexCell,
        leaf_table_cell::LeafTableCell,
    },
    helper_structs::select_column_helper::SelectColumnHelper,
    query_structs::select_query::SelectQuery,
    structs::{b_tree::BTreePageType, table::Table},
    utils::{
        get_dynamic_value::get_dynamic_value, parse_create_sql_to_columns::ColumnDefs,
        parse_index_create_sql::parse_index_create_sql,
        traverse_all_index_leaves::traverse_all_index_leaves,
    },
};
use anyhow::{bail, Result};
use sqlparser::ast::{BinaryOperator, ColumnOption, DataType, Expr};
use std::{
    collections::HashMap,
    fs::File,
    io::{Read, Seek, SeekFrom},
    vec,
};

#[derive(Debug)]
enum IndexOperator {
    Equal(String),
}

fn extract_index_operators_from_where(
    expr: &Expr,
    queried_columns: &[String],
) -> Option<Vec<(String, IndexOperator)>> {
    match expr {
        Expr::BinaryOp { left, op, right } => {
            match op {
                BinaryOperator::And => {
                    let left_res = extract_index_operators_from_where(left, queried_columns)?;
                    let right_res = extract_index_operators_from_where(right, queried_columns)?;
                    let mut all = left_res;
                    all.extend(right_res);
                    Some(all)
                }
                BinaryOperator::Or => {
                    // For OR, we cannot safely use a single index scan
                    None
                }
                BinaryOperator::Eq => match (&**left, &**right) {
                    (Expr::Identifier(ident), Expr::Value(val))
                    | (Expr::Value(val), Expr::Identifier(ident)) => {
                        if queried_columns
                            .iter()
                            .any(|c| c.eq_ignore_ascii_case(&ident.value))
                            || ident.value.eq_ignore_ascii_case("rowid")
                        {
                            let string = match &val.value {
                                sqlparser::ast::Value::Number(s, _) => s.clone().to_string(),
                                sqlparser::ast::Value::SingleQuotedString(ref s)
                                | sqlparser::ast::Value::DoubleQuotedString(ref s) => {
                                    s.clone().to_string()
                                }
                                sqlparser::ast::Value::Boolean(b) => b.to_string(),
                                sqlparser::ast::Value::NationalStringLiteral(ref s) => {
                                    s.clone().to_string()
                                }
                                sqlparser::ast::Value::EscapedStringLiteral(ref s) => {
                                    s.clone().to_string()
                                }
                                other => format!("{:?}", other.clone().into_string()),
                            };

                            Some(vec![(ident.value.clone(), IndexOperator::Equal(string))])
                        } else {
                            Some(vec![])
                        }
                    }
                    _ => Some(vec![]),
                },
                _ => Some(vec![]),
            }
        }
        _ => Some(vec![]),
    }
}

pub fn get_target_rowids(
    file: &mut File,
    index_cells: Vec<&LeafTableCell>,
    query_struct: SelectQuery,
    columns: &ColumnDefs,
    page_size: &u64,
) -> Result<Vec<u64>> {
    if let Some(where_clause) = &query_struct.where_clause {
        let mut wants_rowid = false;
        let mut queried_columns = Vec::with_capacity(columns.len() + 1);
        SelectColumnHelper::extract_columns_from_expr(
            where_clause,
            &mut queried_columns,
            &mut wants_rowid,
        )?;

        let mut index_map: HashMap<String, Table> = HashMap::with_capacity(index_cells.len());
        for index_tbl_cell in index_cells {
            let index_tbl_sql: String = {
                let idx = *index_tbl_cell
                    .cols
                    .get("sql")
                    .ok_or_else(|| anyhow::anyhow!("Missing 'sql' column"))?;
                get_dynamic_value(&index_tbl_cell.body[idx].1)
            };

            let (tbl_name, indexed_key) = parse_index_create_sql(index_tbl_sql)?;

            if tbl_name == query_struct.tbl_name {
                let mut found_col = false;
                for col in columns {
                    if col.0 == indexed_key {
                        found_col = true;
                        break;
                    }
                }
                if !found_col {
                    continue;
                }

                let rootpage_ptr: u64 = {
                    let idx = *index_tbl_cell
                        .cols
                        .get("rootpage")
                        .ok_or_else(|| anyhow::anyhow!("Missing 'rootpage' column"))?;
                    get_dynamic_value(&index_tbl_cell.body[idx].1)
                };

                file.seek(SeekFrom::Start((rootpage_ptr - 1) * *page_size))?;
                let mut root_page = vec![0u8; *page_size as usize];
                file.read_exact(&mut root_page)?;

                let root_table = Table::from_bytes(&root_page, rootpage_ptr);

                index_map.insert(indexed_key, root_table);
            }
        }
        if let Some(index_operators) =
            extract_index_operators_from_where(where_clause, &queried_columns)
        {
            for (col, op) in index_operators {
                if let Some(index_table) = index_map.get(&col) {
                    let rootpage_ptr = index_table.rootpage_ptr;
                    file.seek(SeekFrom::Start((rootpage_ptr - 1) * *page_size))?;
                    let mut root_page = vec![0u8; *page_size as usize];
                    file.read_exact(&mut root_page)?;

                    match op {
                        IndexOperator::Equal(val) => {
                            let mut rowids = Vec::new();

                            match index_table.page_type {
                                BTreePageType::LeafIndex => {
                                    for &ptr in &index_table.cell_pointers {
                                        let start = ptr as usize;
                                        if start >= root_page.len() {
                                            bail!(
                                                "Cell pointer {} out of bounds for leaf index page",
                                                ptr
                                            );
                                        }
                                        let leaf_cell =
                                            LeafIndexCell::from_bytes(&root_page[start..])?;

                                        if leaf_cell.value == val {
                                            rowids.push(leaf_cell.rowid);
                                        }
                                    }
                                }
                                BTreePageType::InteriorIndex => {
                                    let mut leaf_indexes = Vec::new();

                                    for &ptr in &index_table.cell_pointers {
                                        let start = ptr as usize;
                                        if start >= root_page.len() {
                                            bail!(
                                                "Cell pointer {} out of bounds for interior page",
                                                ptr
                                            );
                                        }

                                        let cell =
                                            InteriorIndexCell::from_bytes(&root_page[start..])?;

                                        leaf_indexes.extend(traverse_all_index_leaves(
                                            cell.left_child_ptr as u64,
                                            file,
                                            &(*page_size as u16),
                                            &mut rowids,
                                            &val,
                                        )?);
                                    }

                                    if let Some(right_ptr) = index_table.right_most_pointer {
                                        leaf_indexes.extend(traverse_all_index_leaves(
                                            right_ptr as u64,
                                            file,
                                            &(*page_size as u16),
                                            &mut rowids,
                                            &val,
                                        )?);
                                    }

                                    for leaf_table in &leaf_indexes {
                                        let offset = (leaf_table.rootpage_ptr - 1) * *page_size;

                                        file.seek(SeekFrom::Start(offset))?;
                                        let mut leaf_page = vec![0u8; *page_size as usize];
                                        file.read_exact(&mut leaf_page)?;

                                        for &ptr in &leaf_table.cell_pointers {
                                            let start = ptr as usize;
                                            if start >= leaf_page.len() {
                                                bail!(
                                                    "Cell pointer {} out of bounds for leaf index page",
                                                    ptr
                                                );
                                            }
                                            let leaf_cell =
                                                LeafIndexCell::from_bytes(&leaf_page[start..])?;

                                            if leaf_cell.value == val {
                                                rowids.push(leaf_cell.rowid);
                                            }
                                        }
                                    }
                                }
                                _ => bail!("Unsupported b-table type"),
                            }
                            return Ok(rowids);
                        }
                    }
                }
            }
        }

        let mut primary_int_col: Option<String> = None;
        for (col_name, col_type, col_options) in columns {
            let is_primary = col_options.iter().any(|opt| {
                matches!(
                    &opt.option,
                    ColumnOption::Unique {
                        is_primary: true,
                        ..
                    }
                )
            });
            let is_integer = matches!(col_type, DataType::Int(_) | DataType::Integer(_));
            if is_primary && is_integer {
                primary_int_col = Some(col_name.clone());
                break;
            }
        }

        if let Some(index_ops) = extract_index_operators_from_where(where_clause, &queried_columns)
        {
            for (col, op) in index_ops {
                let is_rowid = col.eq_ignore_ascii_case("rowid");
                let is_primary_int = primary_int_col
                    .as_ref()
                    .map(|primary_col| col.eq_ignore_ascii_case(primary_col))
                    .unwrap_or(false);

                if is_rowid || is_primary_int {
                    let IndexOperator::Equal(val) = op;
                    let parsed = val.parse::<u64>().map_err(|_| {
                        anyhow::anyhow!("Failed to parse value '{}' as u64 for primary key", val)
                    })?;
                    return Ok(vec![parsed]);
                }
            }
        }
        Ok(Vec::new())
    } else {
        Ok(Vec::new())
    }
}
