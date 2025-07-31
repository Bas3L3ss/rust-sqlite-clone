use anyhow::{Ok, Result};

use crate::structs::offset_cursor::OffsetCursor;

#[derive(Debug, Clone)]
pub struct InteriorTableCell {
    pub left_child_ptr: u32,
    pub row_id: u64,
}

impl InteriorTableCell {
    pub fn from_bytes(cell_data: &[u8]) -> Result<Self> {
        let mut cursor = OffsetCursor::new(cell_data);

        let left_child_ptr_bytes = cursor.slice(4)?;

        let left_child_ptr = u32::from_be_bytes([
            left_child_ptr_bytes[0],
            left_child_ptr_bytes[1],
            left_child_ptr_bytes[2],
            left_child_ptr_bytes[3],
        ]) as u32;

        cursor.advance(4)?;

        let (row_id, _) = cursor.decode_varint()?;

        Ok(InteriorTableCell {
            left_child_ptr,
            row_id,
        })
    }
}
