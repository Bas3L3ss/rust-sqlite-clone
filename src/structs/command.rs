use crate::cell_structs::interior_node_cell::InteriorNodeCell;
use crate::cell_structs::leaf_node_cell::LeafNodeCell;
use crate::query_structs::select_query::SelectQuery;
use crate::structs::b_tree::BTreePageType;
use crate::structs::database_header::DatabaseHeader;
use crate::structs::table::Table;
use crate::utils::get_dynamic_value::get_dynamic_value;
use crate::utils::parse_create_sql_to_columns::parse_create_sql_to_columns;
use crate::utils::read_schema_cells::read_schema_cells;
use crate::utils::traverse_all_cells::traverse_all_cells;
use anyhow::{bail, Ok};
use sqlparser::ast::Statement;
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
        let mut page1 = vec![0u8; header.page_size as usize];
        file.read_exact(&mut page1)?;

        let table = Table::from_bytes(&page1, 0);

        // Print .dbinfo fields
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

        let mut table_count = 0;
        let mut index_count = 0;
        let mut trigger_count = 0;
        let mut view_count = 0;

        let schema_cells = read_schema_cells(&page1, &table, file)?;
        for cell in &schema_cells {
            let type_idx = *cell.cols.get("type").ok_or_else(|| {
                anyhow::anyhow!("Could not find 'type' column in sql_schema_cell")
            })?;
            let type_val: String = get_dynamic_value(&cell.body[type_idx].1);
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

        println!("schema rootpage: {}", table.rootpage_ptr);

        println!(
            "first freelist trunk page: {}",
            if header.freelist_page_count > 0 {
                header.freelist_first_trunk_page
            } else {
                0
            }
        );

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

        let schema_cells = read_schema_cells(&page1, &table, file)?;

        let table_names: Vec<String> = schema_cells
            .iter()
            .filter_map(|cell| {
                let type_idx = *cell.cols.get("type")?;
                let type_val: String = get_dynamic_value(&cell.body[type_idx].1);
                if type_val != "table" {
                    return None;
                }
                let tbl_name_idx = *cell.cols.get("tbl_name")?;
                let tbl_name: String = get_dynamic_value(&cell.body[tbl_name_idx].1);
                Some(tbl_name)
            })
            .collect();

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
                    let sql_schema_cells = read_schema_cells(&page1, &table, file)?;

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
                        .ok_or_else(|| {
                            anyhow::anyhow!("No cell found for table '{}'", query_struct.tbl_name)
                        })?;

                    let tbl_sql: String = {
                        let idx = *sql_schema_cell
                            .cols
                            .get("sql")
                            .ok_or_else(|| anyhow::anyhow!("Missing 'sql' column"))?;
                        get_dynamic_value(&sql_schema_cell.body[idx].1)
                    };

                    let mut cols = Vec::new();
                    parse_create_sql_to_columns(&mut cols, tbl_sql)?;
                    let mut data_cells = Vec::new();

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
                                if start >= root_page.len() {
                                    bail!("Cell pointer {} out of bounds for leaf page", ptr);
                                }
                                let cell = LeafNodeCell::from_bytes(
                                    &root_page[start..],
                                    &cols,
                                    Some(query_struct.clone()),
                                    file,
                                )?;
                                if let Some(cell) = cell {
                                    data_cells.push(cell);
                                }
                            }
                        }
                        BTreePageType::InteriorTable => {
                            let mut leaf_tables = Vec::new();
                            for &ptr in &root_table.cell_pointers {
                                let start = ptr as usize;
                                if start >= root_page.len() {
                                    bail!("Cell pointer {} out of bounds for interior page", ptr);
                                }

                                let cell = InteriorNodeCell::from_bytes(&root_page[start..])?;

                                leaf_tables.extend(traverse_all_cells(
                                    cell.left_child_ptr as u64,
                                    file,
                                    &header.page_size,
                                )?);
                            }

                            if let Some(ptr) = root_table.right_most_pointer {
                                let sub_table =
                                    traverse_all_cells(ptr as u64, file, &header.page_size)?;
                                leaf_tables.extend(sub_table);
                            }

                            for leaf_table in &leaf_tables {
                                let offset =
                                    (leaf_table.rootpage_ptr - 1) * header.page_size as u64;
                                file.seek(SeekFrom::Start(offset))?;
                                let mut leaf_page = vec![0u8; header.page_size as usize];
                                file.read_exact(&mut leaf_page)?;
                                for &ptr in &leaf_table.cell_pointers {
                                    let start = ptr as usize;
                                    if start >= leaf_page.len() {
                                        bail!("Cell pointer {} out of bounds for leaf page", ptr);
                                    }
                                    let cell = LeafNodeCell::from_bytes(
                                        &leaf_page[start..],
                                        &cols,
                                        Some(query_struct.clone()),
                                        file,
                                    )?;
                                    if let Some(cell) = cell {
                                        data_cells.push(cell);
                                    }
                                }
                            }
                        }
                        _ => bail!("Unsupported b-table type"),
                    }
                    query_struct.populate(&mut data_cells)?;
                    query_struct.aggragate(&mut data_cells)?;
                    query_struct.print(&mut data_cells)?;
                }
                _ => bail!("Not a covered query."),
            }
        }
        Ok(())
    }
}
