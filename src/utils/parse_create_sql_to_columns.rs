use anyhow::{Ok, Result};
use sqlparser::{
    ast::{ColumnOptionDef, DataType, Statement},
    dialect::SQLiteDialect,
    parser::Parser,
};

pub type ColumnDefs = Vec<(String, DataType, Vec<ColumnOptionDef>)>;

pub fn parse_create_sql_to_columns(cols: &mut ColumnDefs, input: String) -> Result<()> {
    let dialect = SQLiteDialect {};
    let statements = Parser::parse_sql(&dialect, &input)
        .map_err(|e| anyhow::anyhow!("Failed to parse sql: {}", e))?;

    for stmt in statements {
        if let Statement::CreateTable(create_sql) = stmt {
            let columns = create_sql.columns;
            for col in columns {
                cols.push((col.name.value, col.data_type.clone(), col.options));
            }
        }
    }
    Ok(())
}
