use std::{any::Any, collections::HashMap};

use anyhow::{bail, Ok, Result};
use sqlparser::ast::{
    DataType, Expr, Function, FunctionArguments, Query, SelectItem, TableWithJoins,
};

use crate::{structs::data_cell::DataCell, utils::get_dynamic_value::get_dynamic_value};

#[derive(Debug, Clone)]
pub struct SelectQuery {
    pub tbl_name: String,
    pub columns: Vec<SelectItem>,
    pub functions: Vec<SelectItem>,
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

    pub fn aggragate(&self, data_cells: &mut Vec<DataCell>) -> Result<()> {
        if self.functions.is_empty() {
            return Ok(());
        }

        let mut output_body: Vec<(DataType, Box<dyn Any>)> = Vec::new();
        let mut output_cols: HashMap<String, usize> = HashMap::new();

        let first_row = data_cells.get(0);

        fn extract_func_arg_name(func: &Function) -> Option<String> {
            match &func.args {
                FunctionArguments::List(args) => Some(args.args[0].to_string()),
                FunctionArguments::None => None,
                FunctionArguments::Subquery(_) => None,
            }
        }

        // Helper to check if a column exists in the data_cells
        fn column_exists(data_cells: &Vec<DataCell>, col_name: &str) -> bool {
            data_cells
                .iter()
                .any(|cell| cell.cols.contains_key(col_name))
        }

        // Helper to check if a column is Integer type
        fn is_integer_column(data_cells: &Vec<DataCell>, col_name: &str) -> bool {
            for cell in data_cells {
                if let Some(&idx) = cell.cols.get(col_name) {
                    if let DataType::Integer(_) = cell.body[idx].0 {
                        return true;
                    }
                }
            }
            false
        }

        // Compose the output row in the order of columns + functions
        for item in self.columns.iter().chain(self.functions.iter()) {
            match item {
                // Non-aggregate columns: just take the value from the first row (if any)
                SelectItem::UnnamedExpr(Expr::Identifier(ident)) => {
                    let col_name = &ident.value;
                    if let Some(cell) = first_row {
                        if let Some(&idx) = cell.cols.get(col_name) {
                            let (dtype, ref val) = &cell.body[idx];
                            // Clone the value
                            let value: Box<dyn Any> = match dtype {
                                DataType::Text => {
                                    let s: String = get_dynamic_value(val);
                                    Box::new(s)
                                }
                                DataType::Integer(_) => {
                                    let n: u64 = get_dynamic_value(val);
                                    Box::new(n)
                                }
                                _ => Box::new("".to_string()),
                            };
                            output_cols.insert(col_name.clone(), output_body.len());
                            output_body.push((dtype.clone(), value));
                        } else {
                            bail!("column '{}' not found", col_name);
                        }
                    } else {
                        // No rows
                        output_cols.insert(col_name.clone(), output_body.len());
                        output_body.push((DataType::Text, Box::new("".to_string())));
                    }
                }
                SelectItem::ExprWithAlias {
                    expr: Expr::Identifier(ident),
                    alias,
                } => {
                    let col_name = &ident.value;
                    let alias_name = &alias.value;
                    if let Some(cell) = first_row {
                        if let Some(&idx) = cell.cols.get(col_name) {
                            let (dtype, ref val) = &cell.body[idx];
                            let value: Box<dyn Any> = match dtype {
                                DataType::Text => {
                                    let s: String = get_dynamic_value(val);
                                    Box::new(s)
                                }
                                DataType::Integer(_) => {
                                    let n: u64 = get_dynamic_value(val);
                                    Box::new(n)
                                }
                                _ => Box::new("".to_string()),
                            };
                            output_cols.insert(alias_name.clone(), output_body.len());
                            output_body.push((dtype.clone(), value));
                        } else {
                            bail!("column '{}' not found", col_name)
                        }
                    } else {
                        output_cols.insert(alias_name.clone(), output_body.len());
                        output_body.push((DataType::Text, Box::new("".to_string())));
                    }
                }
                // Aggregate functions
                SelectItem::UnnamedExpr(Expr::Function(func)) => {
                    let func_name = func.name.to_string().to_lowercase();
                    let arg_name = extract_func_arg_name(func);
                    let out_name = func_name.clone();
                    let (dtype, value): (DataType, Box<dyn Any>) = match func_name.as_str() {
                        "count" => {
                            // COUNT(*) or COUNT(col)
                            if let Some(arg) = &arg_name {
                                if !column_exists(data_cells, arg) {
                                    bail!("column '{}' not found", arg);
                                } else {
                                    // Count non-null values in the column
                                    let mut count = 0u64;
                                    for cell in data_cells.iter() {
                                        if let Some(&idx) = cell.cols.get(arg) {
                                            let (dtype, ref val) = &cell.body[idx];
                                            match dtype {
                                                DataType::Text => {
                                                    let s: String = get_dynamic_value(val);
                                                    if !s.is_empty() {
                                                        count += 1;
                                                    }
                                                }
                                                DataType::Integer(_) => {
                                                    // For Integer, always count (SQLite counts all, even 0)
                                                    count += 1;
                                                }
                                                _ => {}
                                            }
                                        }
                                    }
                                    (DataType::Integer(None), Box::new(count))
                                }
                            } else {
                                // COUNT(*) - count all rows
                                (DataType::Integer(None), Box::new(data_cells.len() as u64))
                            }
                        }
                        "sum" => {
                            if let Some(arg) = &arg_name {
                                if !column_exists(data_cells, arg) {
                                    bail!("column '{}' not found", arg);
                                } else if !is_integer_column(data_cells, arg) {
                                    eprintln!("Error: SUM only supported for Integer columns");
                                    (DataType::Text, Box::new("invalid type".to_string()))
                                } else {
                                    let mut sum = 0u64;
                                    for cell in data_cells.iter() {
                                        if let Some(&idx) = cell.cols.get(arg) {
                                            let (dtype, ref val) = &cell.body[idx];
                                            if let DataType::Integer(_) = dtype {
                                                let n: u64 = get_dynamic_value(val);
                                                sum += n;
                                            }
                                        }
                                    }
                                    (DataType::Integer(None), Box::new(sum))
                                }
                            } else {
                                eprintln!("Error: SUM requires a column argument");
                                (DataType::Text, Box::new("missing argument".to_string()))
                            }
                        }
                        "avg" => {
                            if let Some(arg) = &arg_name {
                                if !column_exists(data_cells, arg) {
                                    bail!("column '{}' not found", arg);
                                } else if !is_integer_column(data_cells, arg) {
                                    eprintln!("Error: AVG only supported for Integer columns");
                                    (DataType::Text, Box::new("invalid type".to_string()))
                                } else {
                                    let mut sum = 0u64;
                                    let mut count = 0u64;
                                    for cell in data_cells.iter() {
                                        if let Some(&idx) = cell.cols.get(arg) {
                                            let (dtype, ref val) = &cell.body[idx];
                                            if let DataType::Integer(_) = dtype {
                                                let n: u64 = get_dynamic_value(val);
                                                sum += n;
                                                count += 1;
                                            }
                                        }
                                    }
                                    let avg = if count > 0 { sum / count } else { 0 };
                                    (DataType::Integer(None), Box::new(avg))
                                }
                            } else {
                                eprintln!("Error: AVG requires a column argument");
                                (DataType::Text, Box::new("missing argument".to_string()))
                            }
                        }
                        _ => {
                            eprintln!("Error: Unsupported aggregate function '{}'", func_name);
                            (DataType::Text, Box::new("unsupported function".to_string()))
                        }
                    };
                    output_cols.insert(out_name, output_body.len());
                    output_body.push((dtype, value));
                }
                SelectItem::ExprWithAlias {
                    expr: Expr::Function(func),
                    alias,
                } => {
                    let func_name = func.name.to_string().to_lowercase();
                    let arg_name = extract_func_arg_name(func);
                    let out_name = alias.value.clone();
                    let (dtype, value): (DataType, Box<dyn Any>) = match func_name.as_str() {
                        "count" => {
                            if let Some(arg) = &arg_name {
                                if !column_exists(data_cells, arg) {
                                    bail!("column '{}' not found", arg);
                                } else {
                                    let mut count = 0u64;
                                    for cell in data_cells.iter() {
                                        if let Some(&idx) = cell.cols.get(arg) {
                                            let (dtype, ref val) = &cell.body[idx];
                                            match dtype {
                                                DataType::Text => {
                                                    let s: String = get_dynamic_value(val);
                                                    if !s.is_empty() {
                                                        count += 1;
                                                    }
                                                }
                                                DataType::Integer(_) => {
                                                    count += 1;
                                                }
                                                _ => {}
                                            }
                                        }
                                    }
                                    (DataType::Integer(None), Box::new(count))
                                }
                            } else {
                                (DataType::Integer(None), Box::new(data_cells.len() as u64))
                            }
                        }
                        "sum" => {
                            if let Some(arg) = &arg_name {
                                if !column_exists(data_cells, arg) {
                                    bail!("column '{}' not found", arg);
                                } else if !is_integer_column(data_cells, arg) {
                                    eprintln!("Error: SUM only supported for Integer columns");
                                    (DataType::Text, Box::new("invalid type".to_string()))
                                } else {
                                    let mut sum = 0u64;
                                    for cell in data_cells.iter() {
                                        if let Some(&idx) = cell.cols.get(arg) {
                                            let (dtype, ref val) = &cell.body[idx];
                                            if let DataType::Integer(_) = dtype {
                                                let n: u64 = get_dynamic_value(val);
                                                sum += n;
                                            }
                                        }
                                    }
                                    (DataType::Integer(None), Box::new(sum))
                                }
                            } else {
                                eprintln!("Error: SUM requires a column argument");
                                (DataType::Text, Box::new("missing argument".to_string()))
                            }
                        }
                        "avg" => {
                            if let Some(arg) = &arg_name {
                                if !column_exists(data_cells, arg) {
                                    bail!("column '{}' not found", arg);
                                } else if !is_integer_column(data_cells, arg) {
                                    eprintln!("Error: AVG only supported for Integer columns");
                                    (DataType::Text, Box::new("invalid type".to_string()))
                                } else {
                                    let mut sum = 0u64;
                                    let mut count = 0u64;
                                    for cell in data_cells.iter() {
                                        if let Some(&idx) = cell.cols.get(arg) {
                                            let (dtype, ref val) = &cell.body[idx];
                                            if let DataType::Integer(_) = dtype {
                                                let n: u64 = get_dynamic_value(val);
                                                sum += n;
                                                count += 1;
                                            }
                                        }
                                    }
                                    let avg = if count > 0 { sum / count } else { 0 };
                                    (DataType::Integer(None), Box::new(avg))
                                }
                            } else {
                                eprintln!("Error: AVG requires a column argument");
                                (DataType::Text, Box::new("missing argument".to_string()))
                            }
                        }
                        _ => {
                            eprintln!("Error: Unsupported aggregate function '{}'", func_name);
                            (DataType::Text, Box::new("unsupported function".to_string()))
                        }
                    };
                    output_cols.insert(out_name, output_body.len());
                    output_body.push((dtype, value));
                }
                SelectItem::Wildcard(_) => {
                    // Not supported for aggregate queries
                    eprintln!("Error: Wildcard not supported in aggregate queries");
                }
                _ => {
                    // Other select items
                    eprintln!("Error: Unsupported select item in aggregate query");
                }
            }
        }

        // Replace data_cells with a single row containing the aggregate result
        let cell = DataCell {
            row_id: 0,
            record_size: 0,
            record_header_size: 0,
            cols: output_cols,
            body: output_body,
        };
        *data_cells = vec![cell];
        Ok(())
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
