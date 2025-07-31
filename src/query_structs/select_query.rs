use crate::{
    cell_structs::leaf_table_cell::LeafTableCell,
    utils::{clone_box_any::clone_box_any, get_dynamic_value::get_dynamic_value},
};
use anyhow::{bail, Ok, Result};
use sqlparser::ast::{DataType, Expr, FunctionArguments, Query, SelectItem};

#[derive(Debug, Clone)]
pub struct SelectQuery {
    pub tbl_name: String,
    pub columns: Vec<SelectItem>,
    pub where_clause: Option<Expr>,
    pub has_wildcard: bool,
    pub selected_col_names: Vec<String>,
    pub where_col_names: Vec<String>,
}

impl SelectQuery {
    pub fn new(query: Query) -> Self {
        let select_body = query.body.as_select().expect("Expected SELECT");

        let tbl_name = select_body.from[0].relation.to_string();
        let columns = select_body.projection.clone();
        let where_clause = select_body.selection.clone();

        let mut has_wildcard = false;
        let mut selected_col_names = Vec::new();
        let mut where_col_names = Vec::new();

        for item in &columns {
            match item {
                SelectItem::Wildcard(_) => {
                    has_wildcard = true;
                    break;
                }
                SelectItem::UnnamedExpr(Expr::Wildcard(_)) => {
                    has_wildcard = true;
                    break;
                }
                SelectItem::UnnamedExpr(Expr::Identifier(ident)) => {
                    selected_col_names.push(ident.value.clone());
                }
                SelectItem::UnnamedExpr(expr) => {
                    if let Expr::Identifier(ident) = expr {
                        selected_col_names.push(ident.value.clone());
                    } else if let Expr::Function(f) = expr {
                        if let FunctionArguments::List(args) = &f.args {
                            for arg in &args.args {
                                let arg_str = arg.to_string();
                                if arg_str == "*" {
                                    has_wildcard = true;
                                } else {
                                    selected_col_names.push(arg_str);
                                }
                            }
                        }
                    } else {
                        let expr_str = expr.to_string();
                        selected_col_names.push(expr_str);
                    }
                }
                SelectItem::ExprWithAlias { expr, alias } => {
                    if let Expr::Identifier(_ident) = expr {
                        selected_col_names.push(alias.value.clone());
                    }
                }
                _ => {}
            }
        }

        if let Some(expr) = &where_clause {
            fn extract_columns_from_expr(expr: &Expr, col_names: &mut Vec<String>) {
                use sqlparser::ast::Expr::*;
                match expr {
                    Identifier(ident) => {
                        if !col_names.contains(&ident.value) {
                            col_names.push(ident.value.clone());
                        }
                    }
                    CompoundIdentifier(idents) => {
                        if let Some(last) = idents.last() {
                            if !col_names.contains(&last.value) {
                                col_names.push(last.value.clone());
                            }
                        }
                    }
                    BinaryOp { left, right, .. } => {
                        extract_columns_from_expr(left, col_names);
                        extract_columns_from_expr(right, col_names);
                    }
                    Like { expr, pattern, .. } => {
                        extract_columns_from_expr(expr, col_names);
                        extract_columns_from_expr(pattern, col_names);
                    }
                    IsNull(expr) | IsNotNull(expr) => {
                        extract_columns_from_expr(expr, col_names);
                    }
                    Between {
                        expr, low, high, ..
                    } => {
                        extract_columns_from_expr(expr, col_names);
                        extract_columns_from_expr(low, col_names);
                        extract_columns_from_expr(high, col_names);
                    }
                    InList { expr, list, .. } => {
                        extract_columns_from_expr(expr, col_names);
                        for item in list {
                            extract_columns_from_expr(item, col_names);
                        }
                    }
                    Nested(e) => {
                        extract_columns_from_expr(e, col_names);
                    }
                    Value(_) => {}
                    _ => {}
                }
            }
            extract_columns_from_expr(expr, &mut where_col_names);
        }

        SelectQuery {
            tbl_name,
            columns,
            where_clause,
            has_wildcard,
            selected_col_names,
            where_col_names,
        }
    }

    pub fn populate(&self, data_cells: &mut Vec<LeafTableCell>) -> Result<()> {
        let is_wildcard =
            self.columns.len() == 1 && matches!(&self.columns[0], SelectItem::Wildcard(_));
        if is_wildcard {
            return Ok(());
        }

        let mut new_cells: Vec<LeafTableCell> = Vec::with_capacity(data_cells.len());

        for cell in data_cells.iter() {
            let mut body = Vec::with_capacity(self.columns.len());

            for column in self.columns.iter() {
                match column {
                    SelectItem::UnnamedExpr(Expr::Identifier(ident)) => {
                        if let Some(&idx) = cell.cols.get(&ident.value) {
                            let (dt, val) = &cell.body[idx];
                            body.push((dt.clone(), clone_box_any(val)));
                        }
                    }
                    SelectItem::UnnamedExpr(Expr::Function(func)) => match &func.args {
                        FunctionArguments::List(args) => {
                            let col_name = args.args[0].to_string();
                            if col_name == "*" {
                                body.push((DataType::Integer(None), Box::new(1u64)));
                            } else if let Some(&idx) = cell.cols.get(&col_name) {
                                let (dt, val) = &cell.body[idx];
                                match dt {
                                    DataType::Integer(_) => {
                                        body.push((dt.clone(), clone_box_any(val)));
                                    }
                                    _ => {
                                        bail!("Function '{}' only accepts Integer columns, but got {:?}", func.name, dt);
                                    }
                                }
                            }
                        }
                        FunctionArguments::None => {
                            bail!("Must have at least one argument")
                        }
                        other => {
                            bail!("Unsupported type: {other}.")
                        }
                    },
                    SelectItem::Wildcard(_) => {
                        unreachable!("Unreachable.")
                    }
                    other => {
                        bail!("Unsupported type: {other}.")
                    }
                }
            }

            new_cells.push(LeafTableCell::recreate(
                cell.row_id,
                cell.record_size,
                cell.record_header_size,
                cell.cols.clone(),
                body,
            ));
        }

        *data_cells = new_cells;
        Ok(())
    }

    pub fn aggragate(&self, data_cells: &mut Vec<LeafTableCell>) -> Result<()> {
        if data_cells.is_empty() {
            return Ok(());
        }

        let has_function = self
            .columns
            .iter()
            .any(|col| matches!(col, SelectItem::UnnamedExpr(Expr::Function(_))));

        if !has_function {
            return Ok(());
        }

        let first = &data_cells[0];
        let mut aggr_body = Vec::new();

        for (i, col) in self.columns.iter().enumerate() {
            match col {
                // Non-function: just take the first value
                SelectItem::UnnamedExpr(Expr::Identifier(_))
                | SelectItem::ExprWithAlias { .. }
                | SelectItem::UnnamedExpr(Expr::Value(_)) => {
                    let (dt, val) = &data_cells[0].body[i];
                    aggr_body.push((dt.clone(), clone_box_any(val)));
                }
                // Function: aggregate
                SelectItem::UnnamedExpr(Expr::Function(func)) => {
                    let func_name = func.name.to_string().to_lowercase();
                    let args = match &func.args {
                        FunctionArguments::List(args) => &args.args,
                        _ => {
                            bail!("Function must have argument(s)");
                        }
                    };
                    let col_name = args[0].to_string();
                    if col_name == "*" {
                        if func_name == "count" {
                            let count = data_cells.len() as u64;
                            aggr_body.push((DataType::Integer(None), Box::new(count)));
                        } else {
                            bail!("Only COUNT supports * argument");
                        }
                    } else {
                        // Find the index of the column in the body
                        let idx = if let Some(&idx) = data_cells[0].cols.get(&col_name) {
                            idx
                        } else {
                            bail!("Column '{}' not found for aggregation", col_name);
                        };
                        match func_name.as_str() {
                            "sum" => {
                                let mut sum: u64 = 0;
                                for cell in data_cells.iter() {
                                    let (dt, val) = &cell.body[idx];
                                    match dt {
                                        DataType::Integer(_) => {
                                            let v: u64 =
                                                crate::utils::get_dynamic_value::get_dynamic_value(
                                                    val,
                                                );
                                            sum += v;
                                        }
                                        _ => bail!("SUM only supports Integer columns"),
                                    }
                                }
                                aggr_body.push((DataType::Integer(None), Box::new(sum)));
                            }
                            "count" => {
                                let mut count: u64 = 0;
                                for cell in data_cells.iter() {
                                    let (dt, _val) = &cell.body[idx];
                                    match dt {
                                        DataType::Integer(_) => {
                                            count += 1;
                                        }
                                        DataType::Text => {
                                            count += 1;
                                        }
                                        _ => bail!("COUNT only supports Integer or Text columns"),
                                    }
                                }
                                aggr_body.push((DataType::Integer(None), Box::new(count)));
                            }
                            "avg" => {
                                let mut sum: u64 = 0;
                                let mut count: u64 = 0;
                                for cell in data_cells.iter() {
                                    let (dt, val) = &cell.body[idx];
                                    match dt {
                                        DataType::Integer(_) => {
                                            let v: u64 =
                                                crate::utils::get_dynamic_value::get_dynamic_value(
                                                    val,
                                                );
                                            sum += v;
                                            count += 1;
                                        }
                                        _ => bail!("AVG only supports Integer columns"),
                                    }
                                }
                                let avg = if count > 0 {
                                    sum as f64 / count as f64
                                } else {
                                    0.0
                                };
                                aggr_body.push((DataType::Float(None), Box::new(avg)));
                            }
                            _ => bail!("Unsupported aggregation function '{}'", func_name),
                        }
                    }
                }
                SelectItem::Wildcard(_) => {
                    bail!("Wildcard not supported in aggregation");
                }
                other => {
                    bail!("Unsupported select item in aggregation: {other:?}");
                }
            }
        }

        *data_cells = vec![LeafTableCell::recreate(
            first.row_id,
            first.record_size,
            first.record_header_size,
            first.cols.clone(),
            aggr_body,
        )];
        Ok(())
    }

    pub fn print(&self, data_cells: &mut Vec<LeafTableCell>) -> Result<()> {
        for cell in data_cells {
            let mut row_values = Vec::new();
            for data in &cell.body {
                match &data.0 {
                    DataType::Text => {
                        let value: String = get_dynamic_value(&data.1);
                        row_values.push(value);
                    }
                    DataType::Integer(_) => {
                        let value: u64 = get_dynamic_value(&data.1);
                        row_values.push(value.to_string());
                    }
                    DataType::Float(_) => {
                        let value: f64 = get_dynamic_value(&data.1);
                        row_values.push(value.to_string());
                    }
                    other => {
                        bail!("Unsupported type: {other}");
                    }
                }
            }
            if cell.body.len() > 0 {
                println!("{}", row_values.join("|"));
            };
        }
        Ok(())
    }
}
