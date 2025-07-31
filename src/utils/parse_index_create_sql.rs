use anyhow::{bail, Ok, Result};
use sqlparser::{ast::Statement, dialect::SQLiteDialect, parser::Parser};

pub fn parse_index_create_sql(input: String) -> Result<(String, String)> {
    let dialect = SQLiteDialect {};
    let statements = Parser::parse_sql(&dialect, &input)
        .map_err(|e| anyhow::anyhow!("Failed to parse sql: {}", e))?;

    for stmt in statements {
        if let Statement::CreateIndex(create_index) = stmt {
            // Table name
            let table_name = create_index.table_name.to_string();

            if let Some(first_col) = create_index.columns.get(0) {
                let col_name = first_col.to_string();
                return Ok((table_name, col_name));
            } else {
                bail!("No columns found in CREATE INDEX statement");
            }
        }
    }
    bail!("No index found")
}
