use crate::query_structs::select_query::SelectQuery;
use crate::structs::data_cell::DataCell;
use crate::structs::database_header::DatabaseHeader;
use crate::structs::table::Table;
use crate::utils::get_dynamic_value::get_dynamic_value;
use crate::utils::parse_create_sql_to_columns::parse_create_sql_to_columns;
use anyhow::bail;
use sqlparser::ast::{DataType, Statement};
use sqlparser::dialect::SQLiteDialect;
use sqlparser::parser::Parser;
use std::fs::File;
use std::io::{prelude::*, SeekFrom};

#[derive(Debug)]
pub enum Command {
    DotDbInfo,
    DotTables,
    Query(String),
}

impl Command {
    pub fn from_str(cmd: &str) -> Option<Self> {
        match cmd {
            ".dbinfo" => Some(Command::DotDbInfo),
            ".tables" => Some(Command::DotTables),
            s => Some(Command::Query(s.to_string())),
        }
    }
    pub fn handle_dbinfo(&self, file: &mut File) -> anyhow::Result<()> {
        let header = DatabaseHeader::from_file(file)?;
        println!("database page size: {}", header.page_size);

        file.seek(SeekFrom::Start(100))?;
        let mut page1: Vec<u8> = vec![0u8; header.page_size as usize];
        file.read_exact(&mut page1)?;

        let table = Table::from_bytes(&page1);
        println!("number of tables: {}", table.num_cells);

        Ok(())
    }

    pub fn handle_tables(&self, file: &mut File) -> anyhow::Result<()> {
        let header = DatabaseHeader::from_file(file)?;
        file.seek(SeekFrom::Start(100))?;
        let mut page1 = vec![0u8; header.page_size as usize];
        file.read_exact(&mut page1)?;

        let table = Table::from_bytes(&page1);

        let mut table_names: Vec<String> = vec![];

        for ptr in table.cell_pointers {
            let start = ptr.saturating_sub(100) as usize;
            let cell_data = &page1[start..];
            let sql_schema_cell = DataCell::from_bytes(
                cell_data,
                &vec![
                    ("type".to_string(), DataType::Text),
                    ("name".to_string(), DataType::Text),
                    ("tbl_name".to_string(), DataType::Text),
                    ("rootpage".to_string(), DataType::Integer(None)),
                    ("sql".to_string(), DataType::Text),
                ],
                None,
            )?
            .ok_or_else(|| anyhow::anyhow!("Failed to parse sql_schema"))?;

            let tbl_name_idx = *sql_schema_cell.cols.get("tbl_name").ok_or_else(|| {
                anyhow::anyhow!("Could not find 'tbl_name' column in sql_schema_cell")
            })?;

            let tbl_name: String = get_dynamic_value(&sql_schema_cell.body[tbl_name_idx].1);
            table_names.push(tbl_name);
        }
        for table_name in &table_names {
            println!("{}", table_name);
        }
        Ok(())
    }

    pub fn handle_query(&self, file: &mut File, query: &str) -> anyhow::Result<()> {
        let header = DatabaseHeader::from_file(file)?;
        file.seek(SeekFrom::Start(100))?;
        let mut page1 = vec![0u8; header.page_size as usize];
        file.read_exact(&mut page1)?;

        let table = Table::from_bytes(&page1);

        let dialect = SQLiteDialect {};
        let statements = Parser::parse_sql(&dialect, query)
            .map_err(|e| anyhow::anyhow!("Failed to parse sql: {}", e))?;

        for stmt in statements {
            if let Statement::Query(query_ast) = stmt {
                let mut sql_schema_cells: Vec<DataCell> = vec![];
                for ptr in &table.cell_pointers {
                    let start = ptr.saturating_sub(100) as usize;
                    let cell_data = &page1[start..];
                    let cell = DataCell::from_bytes(
                        cell_data,
                        &vec![
                            ("type".to_string(), DataType::Text),
                            ("name".to_string(), DataType::Text),
                            ("tbl_name".to_string(), DataType::Text),
                            ("rootpage".to_string(), DataType::Integer(None)),
                            ("sql".to_string(), DataType::Text),
                        ],
                        None,
                    )?
                    .ok_or_else(|| anyhow::anyhow!("Failed to parse sql_schema"))?;

                    sql_schema_cells.push(cell);
                }

                let query_struct = SelectQuery::new(*query_ast);

                let sql_schema_cell = sql_schema_cells
                    .iter()
                    .find_map(|cell| {
                        cell.cols.get("tbl_name").and_then(|&idx| {
                            let cell_tbl_name: String = get_dynamic_value(&cell.body[idx].1);
                            if cell_tbl_name == query_struct.tbl_name {
                                Some(cell)
                            } else {
                                None
                            }
                        })
                    })
                    .ok_or_else(|| anyhow::anyhow!("Cell not found"))?;

                let tbl_sql: String = {
                    let idx = *sql_schema_cell
                        .cols
                        .get("sql")
                        .ok_or_else(|| anyhow::anyhow!("Missing 'sql' column"))?;
                    get_dynamic_value(&sql_schema_cell.body[idx].1)
                };

                let mut cols = Vec::new();
                parse_create_sql_to_columns(&mut cols, tbl_sql)?;

                let rootpage_ptr: u64 = {
                    let idx = *sql_schema_cell
                        .cols
                        .get("rootpage")
                        .ok_or_else(|| anyhow::anyhow!("Missing 'rootpage' column"))?;
                    get_dynamic_value(&sql_schema_cell.body[idx].1)
                };

                file.seek(SeekFrom::Start(
                    (rootpage_ptr - 1) * header.page_size as u64,
                ))?;
                let mut root_page = vec![0u8; header.page_size as usize];
                file.read_exact(&mut root_page)?;

                let root_table = Table::from_bytes(&root_page);
                println!("{root_page:#?}")
                let mut data_cells = vec![];
                for &ptr in &root_table.cell_pointers {
                    let start = ptr as usize;
                    let cell = DataCell::from_bytes(
                        &root_page[start..],
                        &cols,
                        Some(query_struct.clone()),
                    )?;
                    if let Some(cell) = cell {
                        data_cells.push(cell);
                    }
                }

                query_struct.populate(&mut data_cells)?;
                query_struct.aggragate(&mut data_cells)?;
                query_struct.print(&mut data_cells)?;
            } else {
                bail!("Not a covered query.");
            }
        }
        Ok(())
    }
}
