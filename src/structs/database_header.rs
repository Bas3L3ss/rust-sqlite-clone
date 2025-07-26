use std::{fs::File, io::Read};

use anyhow::Result;

#[derive(Debug)]
pub struct DatabaseHeader {
    pub magic: [u8; 16],
    pub page_size: u16,
    pub file_format_write_version: u8,
    pub file_format_read_version: u8,
    pub reserved_space: u8,
    pub max_embedded_payload_frac: u8,
    pub min_embedded_payload_frac: u8,
    pub leaf_payload_frac: u8,
    pub file_change_counter: u32,
    pub database_size_pages: u32,
    pub first_freelist_trunk_page: u32,
    pub total_freelist_pages: u32,
    pub schema_cookie: u32,
    pub schema_format_number: u32,
    pub default_page_cache_size: u32,
    pub largest_root_btree_page: u32,
    pub text_encoding: u32,
    pub user_version: u32,
    pub incremental_vacuum_mode: u32,
    pub application_id: u32,
    pub version_valid_for: u32,
    pub sqlite_version_number: u32,
}

impl DatabaseHeader {
    pub fn from_file(file: &mut File) -> Result<Self> {
        let mut header = [0; 100];
        file.read_exact(&mut header)?;

        let magic = {
            let mut arr = [0u8; 16];
            arr.copy_from_slice(&header[0..16]);
            arr
        };
        let page_size = u16::from_be_bytes([header[16], header[17]]);
        let file_format_write_version = header[18];
        let file_format_read_version = header[19];
        let reserved_space = header[20];
        let max_embedded_payload_frac = header[21];
        let min_embedded_payload_frac = header[22];
        let leaf_payload_frac = header[23];
        let file_change_counter =
            u32::from_be_bytes([header[24], header[25], header[26], header[27]]);
        let database_size_pages =
            u32::from_be_bytes([header[28], header[29], header[30], header[31]]);
        let first_freelist_trunk_page =
            u32::from_be_bytes([header[32], header[33], header[34], header[35]]);
        let total_freelist_pages =
            u32::from_be_bytes([header[36], header[37], header[38], header[39]]);
        let schema_cookie = u32::from_be_bytes([header[40], header[41], header[42], header[43]]);
        let schema_format_number =
            u32::from_be_bytes([header[44], header[45], header[46], header[47]]);
        let default_page_cache_size =
            u32::from_be_bytes([header[48], header[49], header[50], header[51]]);
        let largest_root_btree_page =
            u32::from_be_bytes([header[52], header[53], header[54], header[55]]);
        let text_encoding = u32::from_be_bytes([header[56], header[57], header[58], header[59]]);
        let user_version = u32::from_be_bytes([header[60], header[61], header[62], header[63]]);
        let incremental_vacuum_mode =
            u32::from_be_bytes([header[64], header[65], header[66], header[67]]);
        let application_id = u32::from_be_bytes([header[68], header[69], header[70], header[71]]);
        // 20 bytes of reserved space: header[72..92]
        let version_valid_for =
            u32::from_be_bytes([header[92], header[93], header[94], header[95]]);
        let sqlite_version_number =
            u32::from_be_bytes([header[96], header[97], header[98], header[99]]);

        Ok(DatabaseHeader {
            magic,
            page_size,
            file_format_write_version,
            file_format_read_version,
            reserved_space,
            max_embedded_payload_frac,
            min_embedded_payload_frac,
            leaf_payload_frac,
            file_change_counter,
            database_size_pages,
            first_freelist_trunk_page,
            total_freelist_pages,
            schema_cookie,
            schema_format_number,
            default_page_cache_size,
            largest_root_btree_page,
            text_encoding,
            user_version,
            incremental_vacuum_mode,
            application_id,
            version_valid_for,
            sqlite_version_number,
        })
    }
}
