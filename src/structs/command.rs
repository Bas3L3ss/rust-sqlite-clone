use crate::cell_structs::leaf_table_cell::LeafTableCell;
use crate::query_structs::select_query::SelectQuery;
use crate::structs::database_header::DatabaseHeader;
use crate::structs::table::Table;
use crate::utils::get_dynamic_value::get_dynamic_value;
use crate::utils::get_target_rowids::get_target_rowids;
use crate::utils::parse_create_sql_to_columns::parse_create_sql_to_columns;
use crate::utils::read_schema_cells::read_schema_cells;
use anyhow::{bail, Ok, Result};
use memmap2::Mmap;
use sqlparser::ast::Statement;
use sqlparser::dialect::SQLiteDialect;
use sqlparser::parser::Parser;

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

    pub fn handle_dbinfo(&self, file_map: &Mmap) -> Result<()> {
        // Read header from the first 100 bytes
        let header = DatabaseHeader::from_file(&mut (&file_map[..100]).as_ref())?;
        let page_size = header.page_size as usize;
        let page1 = &file_map[100..100 + page_size];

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

        let schema_cells = read_schema_cells(&page1, &table, file_map)?;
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

    pub fn handle_tables(&self, file_map: &Mmap) -> Result<()> {
        // Read header from the first 100 bytes
        let header = DatabaseHeader::from_file(&mut (&file_map[..100]).as_ref())?;
        let page_size = header.page_size as usize;
        let page1 = &file_map[100..100 + page_size];

        let table = Table::from_bytes(&page1, 0);

        let schema_cells = read_schema_cells(&page1, &table, file_map)?;

        let table_names: Vec<String> = schema_cells
            .iter()
            .filter_map(|cell| {
                let type_idx = *cell.cols.get("type")?;
                let type_val: String = get_dynamic_value(&cell.body[type_idx].1);

                if type_val != "table" {
                    println!(
                        "{}\n",
                        get_dynamic_value::<String>(&cell.body[*cell.cols.get("sql")?].1)
                    );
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

    pub fn handle_query(&self, file_map: &Mmap, query: &str) -> Result<()> {
        let header = DatabaseHeader::from_file(&mut (&file_map[..100]).as_ref())?;
        let page_size = header.page_size as usize;
        let page1 = &file_map[100..100 + page_size];

        let table = Table::from_bytes(&page1, 0);

        let dialect = SQLiteDialect {};
        let statements = Parser::parse_sql(&dialect, query)
            .map_err(|e| anyhow::anyhow!("Failed to parse sql: {}", e))?;

        for stmt in statements {
            match stmt {
                Statement::Query(query_ast) => {
                    let sql_schema_cells = read_schema_cells(&page1, &table, file_map)?;

                    let query_struct = SelectQuery::new(*query_ast);

                    let table_cell = sql_schema_cells
                        .iter()
                        .find(|cell| {
                            let type_idx = match cell.cols.get("type") {
                                Some(idx) => idx,
                                None => return false,
                            };
                            let type_val: String = get_dynamic_value(&cell.body[*type_idx].1);
                            if type_val != "table" {
                                return false;
                            }
                            let tbl_name_idx = match cell.cols.get("tbl_name") {
                                Some(idx) => idx,
                                None => return false,
                            };
                            let cell_tbl_name: String =
                                get_dynamic_value(&cell.body[*tbl_name_idx].1);
                            cell_tbl_name == query_struct.tbl_name
                        })
                        .ok_or_else(|| {
                            anyhow::anyhow!("No cell found for table '{}'", query_struct.tbl_name)
                        })?;

                    let index_cells: Vec<&LeafTableCell> = sql_schema_cells
                        .iter()
                        .filter(|cell| {
                            let type_idx = match cell.cols.get("type") {
                                Some(idx) => idx,
                                None => return false,
                            };
                            let type_val: String = get_dynamic_value(&cell.body[*type_idx].1);
                            type_val == "index"
                        })
                        .collect();

                    let tbl_sql: String = {
                        let idx = *table_cell
                            .cols
                            .get("sql")
                            .ok_or_else(|| anyhow::anyhow!("Missing 'sql' column"))?;
                        get_dynamic_value(&table_cell.body[idx].1)
                    };

                    let mut cols = Vec::new();
                    parse_create_sql_to_columns(&mut cols, tbl_sql)?;
                    let mut data_cells = Vec::new();

                    let mut target_rowids = get_target_rowids(
                        file_map,
                        index_cells,
                        query_struct.clone(),
                        &cols,
                        &(header.page_size as u64),
                    )?;

                    target_rowids.sort();
                    target_rowids.dedup();

                    let rootpage_ptr: u64 = {
                        let idx = *table_cell
                            .cols
                            .get("rootpage")
                            .ok_or_else(|| anyhow::anyhow!("Missing 'rootpage' column"))?;
                        get_dynamic_value(&table_cell.body[idx].1)
                    };

                    let page_offset = (rootpage_ptr - 1) * header.page_size as u64;
                    let root_page = &file_map[page_offset as usize..][..header.page_size as usize];

                    let root_table = Table::from_bytes(&root_page, rootpage_ptr);
                    if target_rowids.is_empty() {
                        root_table.full_row_scan(
                            file_map,
                            &root_page,
                            &cols,
                            &mut data_cells,
                            header.page_size.clone(),
                            query_struct.clone(),
                        )?;
                    } else {
                        root_table.index_scan(
                            file_map,
                            &root_page,
                            &cols,
                            &mut data_cells,
                            header.page_size.clone(),
                            query_struct.clone(),
                            target_rowids,
                        )?;
                    }

                    let data_cells = query_struct.order_by(data_cells)?; // ordering (unimplemented)
                    let data_cells = query_struct.group_by(data_cells)?; // grouping (unimplemented)
                    let data_cells = query_struct.populate(data_cells)?; // projection
                    let data_cells = query_struct.aggregate(data_cells)?; // aggregation
                    query_struct.print(data_cells)?;
                }
                _ => bail!("Not a covered query."),
            }
        }
        Ok(())
    }
}
