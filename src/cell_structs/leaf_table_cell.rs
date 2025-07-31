use crate::{
    query_structs::select_query::SelectQuery,
    structs::{offset_cursor::OffsetCursor, where_evaluator::WhereEvaluator},
    utils::{get_column_size::get_column_size, parse_create_sql_to_columns::ColumnDefs},
};
use anyhow::{bail, Ok, Result};
use memmap2::Mmap;
use sqlparser::ast::{ColumnOption, DataType};
use std::{any::Any, collections::HashMap};

#[derive(Debug)]
pub struct LeafTableCell {
    pub row_id: u64,
    pub record_size: u64,
    pub record_header_size: u64,
    pub cols: HashMap<String, usize>,
    pub body: Vec<(DataType, Box<dyn Any>)>,
}

impl LeafTableCell {
    pub fn from_bytes(
        cell_data: &[u8],
        columns: &ColumnDefs,
        query_struct: Option<SelectQuery>,
        file_map: &Mmap,
        target_rowids: &Vec<u64>,
    ) -> Result<Option<Self>> {
        let mut cursor = OffsetCursor::new(cell_data);

        let (record_size, _) = cursor.decode_varint()?;
        let (row_id, _) = cursor.decode_varint()?;

        if !target_rowids.is_empty() && target_rowids.binary_search(&row_id).is_err() {
            return Ok(None);
        }

        let (record_header_size, _) = cursor.decode_varint()?;

        let mut total_body_size = 0;
        let cols_size = Self::get_column_sizes(&mut cursor, columns, &mut total_body_size)?;

        let mut body_bytes = Vec::with_capacity(record_size as usize);
        let body_start = cursor.pos;
        let body_end = body_start + total_body_size;

        if body_end > cell_data.len() {
            // Copy what we have
            body_bytes.extend_from_slice(&cell_data[body_start..]);
            // Fetch the rest from overflow pages
            let mut bytes_needed = (record_size as usize) - body_bytes.len();
            let mut next_overflow_ptr = Self::read_overflow_ptr(cell_data, record_header_size)?;
            let page_size = Self::get_file_page_size(file_map)?;

            while next_overflow_ptr != 0 && bytes_needed > 0 {
                let (overflow_data, next_ptr) =
                    Self::read_overflow_page(file_map, next_overflow_ptr, page_size)?;

                let take = std::cmp::min(bytes_needed, overflow_data.len());

                body_bytes.extend_from_slice(&overflow_data[..take]);

                bytes_needed -= take;

                next_overflow_ptr = next_ptr;
            }
            if bytes_needed > 0 {
                bail!("Not enough overflow data to reconstruct cell body");
            }
        } else {
            body_bytes.extend_from_slice(&cell_data[body_start..body_end]);
        }

        let mut cols = HashMap::with_capacity(columns.len() + 1);
        let mut body = Vec::with_capacity(columns.len() + 1);
        let mut body_cursor = OffsetCursor::new(&body_bytes);

        if let Some(query) = &query_struct {
            let has_wildcard = query.has_wildcard;
            let mut selected_col_names = query.selected_col_names.clone();
            selected_col_names.extend(query.where_col_names.iter().cloned());
            selected_col_names.sort();
            selected_col_names.dedup();

            for name in &selected_col_names {
                if name != "*" && !columns.iter().any(|(col, _, _)| col == name) {
                    if name != "rowid" {
                        bail!("Column '{}' not found in table columns", name);
                    }
                }
            }

            let mut ptr = 0;
            for (size, (col_name, col_type, col_def_options)) in
                cols_size.iter().zip(columns.iter())
            {
                if has_wildcard || selected_col_names.contains(col_name) {
                    let is_primary_key = col_def_options.iter().any(|opt| {
                        matches!(
                            &opt.option,
                            ColumnOption::Unique {
                                is_primary: true,
                                ..
                            }
                        )
                    });

                    let use_rowid = is_primary_key
                        && matches!(col_type, DataType::Int(_) | DataType::Integer(_));

                    if use_rowid {
                        body.push((col_type.clone(), Box::new(row_id) as Box<dyn Any>));
                        cols.insert(col_name.clone(), ptr);
                    } else {
                        let value = Self::get_data(col_type, &body_cursor, *size)?;
                        body.push((col_type.clone(), value));
                        cols.insert(col_name.clone(), ptr);
                    }
                    ptr += 1;
                }
                body_cursor.advance(*size)?;
            }

            let mut rowid_ptr: Option<usize> = None;
            if selected_col_names.contains(&"rowid".to_string()) && !cols.contains_key("rowid") {
                body.push((DataType::Integer(None), Box::new(row_id)));
                rowid_ptr = Some(body.len() - 1);
                cols.insert("rowid".to_string(), rowid_ptr.unwrap());
            }
            if let Some(expr) = &query.where_clause {
                if !WhereEvaluator::validate_where(expr, &body, &cols)? {
                    return Ok(None);
                }
            }

            if !query
                .selected_col_names
                .iter()
                .any(|name| name.eq_ignore_ascii_case("rowid"))
            {
                if let Some(idx) = rowid_ptr {
                    // Remove from body
                    if idx < body.len() {
                        body.remove(idx);
                    }
                    cols.remove("rowid");
                    for v in cols.values_mut() {
                        if *v > idx {
                            *v -= 1;
                        }
                    }
                }
            }

            Ok(Some(LeafTableCell {
                row_id,
                record_size,
                record_header_size,
                cols,
                body,
            }))
        } else {
            for (i, (size, (col_name, col_type, _))) in
                cols_size.iter().zip(columns.iter()).enumerate()
            {
                let value = Self::get_data(col_type, &body_cursor, *size)?;
                body.push((col_type.clone(), value));
                body_cursor.advance(*size)?;
                cols.insert(col_name.clone(), i);
            }

            Ok(Some(LeafTableCell {
                cols,
                record_header_size,
                record_size,
                row_id,
                body,
            }))
        }
    }

    fn get_file_page_size(file_map: &Mmap) -> Result<u16> {
        if file_map.len() < 18 {
            bail!("File map too small to read page size");
        }
        let buf = &file_map[16..18];
        Ok(u16::from_be_bytes([buf[0], buf[1]]))
    }

    fn read_overflow_ptr(cell_data: &[u8], record_header_size: u64) -> Result<u64> {
        let in_page_payload_offset = record_header_size as usize;
        let in_page_payload_len = cell_data.len().saturating_sub(in_page_payload_offset);
        let overflow_ptr_offset = in_page_payload_offset + in_page_payload_len;
        if cell_data.len() < overflow_ptr_offset + 4 {
            bail!("Cell data too short for overflow pointer");
        }
        let ptr = u32::from_be_bytes([
            cell_data[overflow_ptr_offset],
            cell_data[overflow_ptr_offset + 1],
            cell_data[overflow_ptr_offset + 2],
            cell_data[overflow_ptr_offset + 3],
        ]);
        Ok(ptr as u64)
    }

    fn read_overflow_page(
        file_map: &Mmap,
        page_ptr: u64,
        page_size: u16,
    ) -> Result<(Vec<u8>, u64)> {
        let offset = ((page_ptr - 1) * page_size as u64) as usize;
        let page_end = offset + page_size as usize;
        if file_map.len() < page_end {
            bail!("File map too small to read overflow page");
        }
        let page = &file_map[offset..page_end];
        if page.len() < 4 {
            bail!("Overflow page too small to read next pointer");
        }
        let next_ptr = u32::from_be_bytes([page[0], page[1], page[2], page[3]]) as u64;
        let data = page[4..].to_vec();
        Ok((data, next_ptr))
    }

    fn get_column_sizes(
        cursor: &mut OffsetCursor,
        columns: &ColumnDefs,
        total_size: &mut usize,
    ) -> Result<Vec<usize>> {
        let mut sizes = Vec::with_capacity(columns.len());
        for _ in 0..columns.len() {
            let (col, _) = cursor.decode_varint()?;
            let sz = get_column_size(col)?;
            *total_size += sz;
            sizes.push(sz);
        }
        Ok(sizes)
    }

    fn get_data(
        col_type: &DataType,
        body_cursor: &OffsetCursor,
        size: usize,
    ) -> Result<Box<dyn Any>> {
        match col_type {
            DataType::Text => {
                let s = String::from_utf8_lossy(body_cursor.slice(size)?).to_string();
                Ok(Box::new(s))
            }
            DataType::Integer(_) => {
                let int_val = body_cursor
                    .slice(size)?
                    .iter()
                    .fold(0u64, |acc, &b| (acc << 8) | b as u64);
                Ok(Box::new(int_val))
            }
            _ => bail!(
                "Unsupported data type in LeafTableCell::from_bytes: {:?}",
                col_type
            ),
        }
    }
    pub fn recreate(
        row_id: u64,
        record_size: u64,
        record_header_size: u64,
        cols: HashMap<String, usize>,
        body: Vec<(DataType, Box<dyn Any>)>,
    ) -> Self {
        Self {
            row_id,
            record_size,
            record_header_size,
            cols,
            body,
        }
    }
}
