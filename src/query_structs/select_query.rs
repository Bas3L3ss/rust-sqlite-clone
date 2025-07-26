use std::collections::HashMap;

use sqlparser::ast::{DataType, Expr, Query, SelectItem, TableWithJoins};

use crate::{structs::data_cell::DataCell, utils::get_dynamic_value::get_dynamic_value};

#[derive(Debug, Clone)]
pub struct SelectQuery {
    pub tbl_name: String,
    pub columns: Vec<SelectItem>,   // Only non-function columns
    pub functions: Vec<SelectItem>, // Only function expressions
    pub joins: Vec<TableWithJoins>,
    pub where_clause: Option<Expr>,
}

impl SelectQuery {
    pub fn new(query: Query) -> Self {
        let select_body = query.body.as_select().expect("Expected SELECT");
        let tbl_name = select_body.from[0].relation.to_string();

        let mut columns = Vec::new();
        let mut functions = Vec::new();
        for item in &select_body.projection {
            match item {
                SelectItem::UnnamedExpr(Expr::Function(_))
                | SelectItem::ExprWithAlias {
                    expr: Expr::Function(_),
                    ..
                } => {
                    functions.push(item.clone());
                }
                _ => {
                    columns.push(item.clone());
                }
            }
        }

        let joins = select_body.from.clone();
        let where_clause = select_body.selection.clone();

        SelectQuery {
            tbl_name,
            columns,
            functions,
            joins,
            where_clause,
        }
    }

    pub fn aggragate(&self, data_cells: &mut Vec<DataCell>) {
        // Only aggregate if there are function expressions
        if self.functions.is_empty() {
            return;
        }

        let mut new_cells: Vec<DataCell> = Vec::new();

        for func_item in &self.functions {
            if let SelectItem::UnnamedExpr(Expr::Function(func)) = func_item {
                if func.name.to_string().to_lowercase() == "count" {
                    let count = data_cells.len() as u64;

                    let mut cols = HashMap::new();
                    cols.insert("count".to_string(), 0);
                    let mut body = Vec::new();
                    body.push((
                        DataType::Integer(None),
                        Box::new(count) as Box<dyn std::any::Any>,
                    ));
                    let cell = DataCell {
                        row_id: 0,
                        record_size: 0,
                        record_header_size: 0,
                        cols,
                        body,
                    };
                    new_cells.push(cell);
                }
            } else if let SelectItem::ExprWithAlias {
                expr: Expr::Function(func),
                alias,
            } = func_item
            {
                if func.name.to_string().to_lowercase() == "count" {
                    let count = data_cells.len() as u64;
                    use std::collections::HashMap;
                    let mut cols = HashMap::new();
                    cols.insert(alias.value.clone(), 0);
                    let mut body = Vec::new();
                    body.push((
                        DataType::Integer(None),
                        Box::new(count) as Box<dyn std::any::Any>,
                    ));
                    let cell = DataCell {
                        row_id: 0,
                        record_size: 0,
                        record_header_size: 0,
                        cols,
                        body,
                    };
                    new_cells.push(cell);
                }
            }
        }

        if !new_cells.is_empty() {
            *data_cells = new_cells;
        }
    }

    pub fn print(&self, data_cells: &mut Vec<DataCell>) {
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
                    other => {
                        row_values.push(format!("Unsupported({:?})", other));
                    }
                }
            }
            if cell.body.len() > 0 {
                println!("{}", row_values.join("|"));
            }
        }
    }
}
