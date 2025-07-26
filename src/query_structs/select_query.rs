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

    pub fn aggragate(&self) {}

    pub fn print(&self, data_cells: &mut Vec<DataCell>) {
        for cell in data_cells {
            let mut row_values = Vec::new();
            println!("{:#?}", cell.cols);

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
