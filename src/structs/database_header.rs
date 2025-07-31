use anyhow::Result;

#[derive(Debug)]
pub struct DatabaseHeader {
    pub magic: [u8; 16],
    pub page_size: u16,
    pub write_version: u8,
    pub read_version: u8,
    pub reserved_space: u8,
    pub max_embedded_payload_frac: u8,
    pub min_embedded_payload_frac: u8,
    pub leaf_payload_frac: u8,
    pub file_change_counter: u32,
    pub db_size_in_pages: u32,
    pub freelist_first_trunk_page: u32,
    pub freelist_page_count: u32,
    pub schema_cookie: u32,
    pub schema_format_number: u32,
    pub default_cache_size: u32,
    pub largest_root_page_number: u32,
    pub text_encoding: u32,
    pub user_version: u32,
    pub incremental_vacuum_mode: u32,
    pub application_id: u32,
    pub version_valid_for: u32,
    pub sqlite_version_number: u32,
}

impl DatabaseHeader {
    pub fn from_file(header_bytes: &[u8]) -> Result<Self> {
        if header_bytes.len() < 100 {
            anyhow::bail!("Header bytes slice must be at least 100 bytes");
        }
        let header = &header_bytes[..100];

        let magic = {
            let mut arr = [0u8; 16];
            arr.copy_from_slice(&header[0..16]);
            arr
        };
        let page_size = u16::from_be_bytes([header[16], header[17]]);
        let write_version = header[18];
        let read_version = header[19];
        let reserved_space = header[20];
        let max_embedded_payload_frac = header[21];
        let min_embedded_payload_frac = header[22];
        let leaf_payload_frac = header[23];
        let file_change_counter =
            u32::from_be_bytes([header[24], header[25], header[26], header[27]]);
        let db_size_in_pages = u32::from_be_bytes([header[28], header[29], header[30], header[31]]);
        let freelist_first_trunk_page =
            u32::from_be_bytes([header[32], header[33], header[34], header[35]]);
        let freelist_page_count =
            u32::from_be_bytes([header[36], header[37], header[38], header[39]]);
        let schema_cookie = u32::from_be_bytes([header[40], header[41], header[42], header[43]]);
        let schema_format_number =
            u32::from_be_bytes([header[44], header[45], header[46], header[47]]);
        let default_cache_size =
            u32::from_be_bytes([header[48], header[49], header[50], header[51]]);
        let largest_root_page_number =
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
            write_version,
            read_version,
            reserved_space,
            max_embedded_payload_frac,
            min_embedded_payload_frac,
            leaf_payload_frac,
            file_change_counter,
            db_size_in_pages,
            freelist_first_trunk_page,
            freelist_page_count,
            schema_cookie,
            schema_format_number,
            default_cache_size,
            largest_root_page_number,
            text_encoding,
            user_version,
            incremental_vacuum_mode,
            application_id,
            version_valid_for,
            sqlite_version_number,
        })
    }
}
