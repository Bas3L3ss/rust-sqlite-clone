use sqlparser::{
    ast::{DataType, Statement},
    dialect::SQLiteDialect,
    parser::Parser,
};

pub fn parse_create_sql_to_columns(cols: &mut Vec<(String, DataType)>, input: String) {
    let dialect = SQLiteDialect {};
    let statements = Parser::parse_sql(&dialect, &input)
        .expect(format!("Failed to parse sql: {input}").as_str());

    for stmt in statements {
        if let Statement::CreateTable(create_sql) = stmt {
            let columns = create_sql.columns;
            for col in columns {
                cols.push((col.name.value, col.data_type.clone()));
            }
        }
    }
}
