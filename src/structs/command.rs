use crate::cell_structs::interior_node_cell::InteriorNodeCell;
use crate::cell_structs::leaf_node_cell::LeafNodeCell;
use crate::query_structs::select_query::SelectQuery;
use crate::structs::b_tree::BTreePageType;
use crate::structs::database_header::DatabaseHeader;
use crate::structs::table::Table;
use crate::utils::get_dynamic_value::get_dynamic_value;
use crate::utils::parse_create_sql_to_columns::parse_create_sql_to_columns;
use crate::utils::tranverse_cell::tranverse_cell;
use anyhow::{bail, Ok};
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
        file.seek(SeekFrom::Start(100))?;
        let mut page1: Vec<u8> = vec![0u8; header.page_size as usize];
        file.read_exact(&mut page1)?;

        let table = Table::from_bytes(&page1, 0);

        // .dbinfo fields, modeled after sqlite3 .dbinfo
        // See: https://sqlite.org/cli.html#dbinfo

        // 1. file format
        println!("database page size: {}", header.page_size);
        println!("write format: {}", header.write_version);
        println!("read format: {}", header.read_version);
        println!("reserved bytes per page: {}", header.reserved_space);
        println!("file change counter: {}", header.file_change_counter);
        println!("database page count: {}", header.db_size_in_pages);
        println!("freelist page count: {}", header.freelist_page_count);
        println!("schema cookie: {}", header.schema_cookie);
        println!("schema format number: {}", header.schema_format_number);
        println!("default cache size: {}", header.default_cache_size);
        println!("autovacuum top root: {}", header.largest_root_page_number);
        println!("incremental vacuum: {}", header.incremental_vacuum_mode);
        println!("application id: {}", header.application_id);
        println!("software version: {}", header.sqlite_version_number);

        // 2. Count tables, indexes, triggers, views
        let mut table_count = 0;
        let mut index_count = 0;
        let mut trigger_count = 0;
        let mut view_count = 0;

        for ptr in table.cell_pointers.iter() {
            let start = ptr.saturating_sub(100) as usize;
            let cell_data = &page1[start..];
            let sql_schema_cell = LeafNodeCell::from_bytes(
                cell_data,
                &vec![
                    ("type".to_string(), DataType::Text, vec![]),
                    ("name".to_string(), DataType::Text, vec![]),
                    ("tbl_name".to_string(), DataType::Text, vec![]),
                    ("rootpage".to_string(), DataType::Integer(None), vec![]),
                    ("sql".to_string(), DataType::Text, vec![]),
                ],
                None,
            )?
            .ok_or_else(|| anyhow::anyhow!("Failed to parse sql_schema"))?;

            let type_idx = *sql_schema_cell.cols.get("type").ok_or_else(|| {
                anyhow::anyhow!("Could not find 'type' column in sql_schema_cell")
            })?;

            let type_val: String = get_dynamic_value(&sql_schema_cell.body[type_idx].1);
            match type_val.as_str() {
                "table" => table_count += 1,
                "index" => index_count += 1,
                "trigger" => trigger_count += 1,
                "view" => view_count += 1,
                _ => {}
            }
        }

        println!("number of tables: {}", table_count);
        println!("number of indexes: {}", index_count);
        println!("number of triggers: {}", trigger_count);
        println!("number of views: {}", view_count);

        // 3. Root page of sqlite_schema
        println!("schema rootpage: {}", table.rootpage_ptr);

        // 4. Show first freelist trunk page (if any)
        if header.freelist_page_count > 0 {
            println!(
                "first freelist trunk page: {}",
                header.freelist_first_trunk_page
            );
        } else {
            println!("first freelist trunk page: 0");
        }

        // 5. Show text encoding
        let encoding = match header.text_encoding {
            1 => "UTF-8",
            2 => "UTF-16le",
            3 => "UTF-16be",
            _ => "unknown",
        };
        println!("text encoding: {} ({})", header.text_encoding, encoding);

        Ok(())
    }

    pub fn handle_tables(&self, file: &mut File) -> anyhow::Result<()> {
        let header = DatabaseHeader::from_file(file)?;
        file.seek(SeekFrom::Start(100))?;
        let mut page1 = vec![0u8; header.page_size as usize];
        file.read_exact(&mut page1)?;

        let table = Table::from_bytes(&page1, 0);

        let mut table_names: Vec<String> = vec![];

        for ptr in table.cell_pointers {
            let start = ptr.saturating_sub(100) as usize;
            let cell_data = &page1[start..];
            let sql_schema_cell = LeafNodeCell::from_bytes(
                cell_data,
                &vec![
                    ("type".to_string(), DataType::Text, vec![]),
                    ("name".to_string(), DataType::Text, vec![]),
                    ("tbl_name".to_string(), DataType::Text, vec![]),
                    ("rootpage".to_string(), DataType::Integer(None), vec![]),
                    ("sql".to_string(), DataType::Text, vec![]),
                ],
                None,
            )?
            .ok_or_else(|| anyhow::anyhow!("Failed to parse sql_schema"))?;

            let type_idx = *sql_schema_cell.cols.get("type").ok_or_else(|| {
                anyhow::anyhow!("Could not find 'type' column in sql_schema_cell")
            })?;

            let type_val: String = get_dynamic_value(&sql_schema_cell.body[type_idx].1);
            if type_val != "table" {
                continue;
            }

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

        let table = Table::from_bytes(&page1, 0);

        let dialect = SQLiteDialect {};
        let statements = Parser::parse_sql(&dialect, query)
            .map_err(|e| anyhow::anyhow!("Failed to parse sql: {}", e))?;

        for stmt in statements {
            match stmt {
                Statement::Query(query_ast) => {
                    let mut sql_schema_cells: Vec<LeafNodeCell> = vec![];
                    for ptr in &table.cell_pointers {
                        let start = ptr.saturating_sub(100) as usize;
                        let cell_data = &page1[start..];
                        let cell = LeafNodeCell::from_bytes(
                            cell_data,
                            &vec![
                                ("type".to_string(), DataType::Text, vec![]),
                                ("name".to_string(), DataType::Text, vec![]),
                                ("tbl_name".to_string(), DataType::Text, vec![]),
                                ("rootpage".to_string(), DataType::Integer(None), vec![]),
                                ("sql".to_string(), DataType::Text, vec![]),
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
                    let mut data_cells = vec![];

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

                    let root_table = Table::from_bytes(&root_page, rootpage_ptr);
                    match root_table.page_type {
                        BTreePageType::LeafTable => {
                            for &ptr in &root_table.cell_pointers {
                                let start = ptr as usize;
                                let cell = LeafNodeCell::from_bytes(
                                    &root_page[start..],
                                    &cols,
                                    Some(query_struct.clone()),
                                )?;
                                if let Some(cell) = cell {
                                    data_cells.push(cell);
                                }
                            }
                        }

                        BTreePageType::InteriorTable => {
                            let mut leaf_tables: Vec<Table> = Vec::new();

                            for &ptr in &root_table.cell_pointers {
                                let start = ptr as usize;
                                let cell = InteriorNodeCell::from_bytes(&root_page[start..])?;

                                leaf_tables.push(tranverse_cell(
                                    cell.left_child_ptr as u64,
                                    file,
                                    &header.page_size,
                                )?);
                            }

                            for leaf_table in &leaf_tables {
                                let offset =
                                    (leaf_table.rootpage_ptr - 1) * header.page_size as u64;
                                file.seek(SeekFrom::Start(offset))?;
                                let mut leaf_page = vec![0u8; header.page_size as usize];
                                file.read_exact(&mut leaf_page)?;

                                for &ptr in &leaf_table.cell_pointers {
                                    let start = ptr as usize;
                                    let cell = LeafNodeCell::from_bytes(
                                        &leaf_page[start..],
                                        &cols,
                                        Some(query_struct.clone()),
                                    )?;
                                    if let Some(cell) = cell {
                                        data_cells.push(cell);
                                    }
                                }
                            }
                        }
                        _ => {
                            bail!("Unsupported b-table type")
                        }
                    }
                    query_struct.populate(&mut data_cells)?;
                    query_struct.aggragate(&mut data_cells)?;
                    query_struct.print(&mut data_cells)?;
                }
                _ => {
                    bail!("Not a covered query.");
                }
            }
        }
        Ok(())
    }
}
