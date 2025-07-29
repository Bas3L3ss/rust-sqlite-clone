use anyhow::{bail, Ok, Result};
use sqlparser::ast::{DataType, Expr, FunctionArguments, Query, SelectItem, TableWithJoins};

use crate::{
    cell_structs::leaf_node_cell::LeafNodeCell,
    utils::{clone_box_any::clone_box_any, get_dynamic_value::get_dynamic_value},
};

#[derive(Debug, Clone)]
pub struct SelectQuery {
    pub tbl_name: String,
    pub columns: Vec<SelectItem>,
    pub joins: Vec<TableWithJoins>,
    pub where_clause: Option<Expr>,
}

impl SelectQuery {
    pub fn new(query: Query) -> Self {
        let select_body = query.body.as_select().expect("Expected SELECT");

        let tbl_name = select_body.from[0].relation.to_string();

        let columns = select_body.projection.clone();

        let joins = select_body.from.clone();
        let where_clause = select_body.selection.clone();

        SelectQuery {
            tbl_name,
            columns,
            joins,
            where_clause,
        }
    }

    pub fn populate(&self, data_cells: &mut Vec<LeafNodeCell>) -> Result<()> {
        let is_wildcard =
            self.columns.len() == 1 && matches!(&self.columns[0], SelectItem::Wildcard(_));
        if is_wildcard {
            return Ok(());
        }

        let mut new_cells: Vec<LeafNodeCell> = Vec::with_capacity(data_cells.len());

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
                    // Handle functions (sum, count, avg) by taking their first argument as the column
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

            new_cells.push(LeafNodeCell {
                row_id: cell.row_id,
                record_size: cell.record_size,
                record_header_size: cell.record_header_size,
                cols: cell.cols.clone(),
                body,
            });
        }

        *data_cells = new_cells;
        Ok(())
    }

    pub fn aggragate(&self, data_cells: &mut Vec<LeafNodeCell>) -> Result<()> {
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

        // For each column in the select list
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

        *data_cells = vec![LeafNodeCell {
            row_id: first.row_id,
            record_size: first.record_size,
            record_header_size: first.record_header_size,
            cols: first.cols.clone(),
            body: aggr_body,
        }];
        Ok(())
    }

    pub fn print(&self, data_cells: &mut Vec<LeafNodeCell>) -> Result<()> {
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
