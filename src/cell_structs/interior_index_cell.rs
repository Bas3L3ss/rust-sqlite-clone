use anyhow::{bail, Result};

use crate::structs::offset_cursor::OffsetCursor;

#[derive(Debug, Clone)]
pub struct InteriorIndexCell {
    pub left_child_ptr: u32,
    pub rowid: u64,
    pub value: String,
}

impl InteriorIndexCell {
    pub fn from_bytes(data: &[u8]) -> Result<Self> {
        let mut cursor = OffsetCursor::new(data);

        // 4 bytes: left child pointer
        let left_child_ptr_bytes = cursor.slice(4)?;
        let left_child_ptr = u32::from_be_bytes([
            left_child_ptr_bytes[0],
            left_child_ptr_bytes[1],
            left_child_ptr_bytes[2],
            left_child_ptr_bytes[3],
        ]);

        cursor.advance(4)?;

        // Next: payload (varint size), then header (varint size), then serial types, then payload
        let _payload_size = cursor.decode_varint()?; // skip payload size

        let (header_size, _) = cursor.decode_varint()?;
        let header_start = cursor.pos;
        let mut serial_types = Vec::new();
        while cursor.pos - header_start < (header_size as usize - 1) {
            let (serial_type, _) = cursor.decode_varint()?;
            serial_types.push(serial_type);
        }

        let mut rowid: u64 = 0;
        let mut value = String::new();

        for serial_type in serial_types {
            Self::handle_serial_type(serial_type, &mut cursor, data, &mut rowid, &mut value)?;
        }

        Ok(Self {
            left_child_ptr,
            rowid,
            value,
        })
    }

    fn handle_serial_type(
        serial_type: u64,
        cursor: &mut OffsetCursor,
        data: &[u8],
        rowid: &mut u64,
        value: &mut String,
    ) -> Result<()> {
        match serial_type {
            0 => {
                bail!("NULL serial type not supported for interior index cell");
            }
            1 => {
                if cursor.pos + 1 > data.len() {
                    bail!("Not enough bytes for i8");
                }
                let v = data[cursor.pos] as i8 as i64;
                cursor.pos += 1;
                *rowid = v as u64;
            }
            2 => {
                if cursor.pos + 2 > data.len() {
                    bail!("Not enough bytes for i16");
                }
                let mut arr = [0u8; 2];
                arr.copy_from_slice(&data[cursor.pos..cursor.pos + 2]);
                let v = i16::from_be_bytes(arr) as i64;
                cursor.pos += 2;
                *rowid = v as u64;
            }
            3 => {
                if cursor.pos + 3 > data.len() {
                    bail!("Not enough bytes for 3-byte int");
                }
                let b = &data[cursor.pos..cursor.pos + 3];
                let v = ((b[0] as i64) << 16) | ((b[1] as i64) << 8) | (b[2] as i64);
                let v = if v & 0x800000 != 0 { v | !0xFFFFFF } else { v };
                cursor.pos += 3;
                *rowid = v as u64;
            }
            4 => {
                if cursor.pos + 4 > data.len() {
                    bail!("Not enough bytes for i32");
                }
                let mut arr = [0u8; 4];
                arr.copy_from_slice(&data[cursor.pos..cursor.pos + 4]);
                let v = i32::from_be_bytes(arr) as i64;
                cursor.pos += 4;
                *rowid = v as u64;
            }
            5 => {
                if cursor.pos + 6 > data.len() {
                    bail!("Not enough bytes for 6-byte int");
                }
                let b = &data[cursor.pos..cursor.pos + 6];
                let v = ((b[0] as i64) << 40)
                    | ((b[1] as i64) << 32)
                    | ((b[2] as i64) << 24)
                    | ((b[3] as i64) << 16)
                    | ((b[4] as i64) << 8)
                    | (b[5] as i64);
                let v = if v & 0x800000000000 != 0 {
                    v | !0xFFFFFFFFFFFF
                } else {
                    v
                };
                cursor.pos += 6;
                *rowid = v as u64;
            }
            6 => {
                if cursor.pos + 8 > data.len() {
                    bail!("Not enough bytes for i64");
                }
                let mut arr = [0u8; 8];
                arr.copy_from_slice(&data[cursor.pos..cursor.pos + 8]);
                let v = i64::from_be_bytes(arr);
                cursor.pos += 8;
                *rowid = v as u64;
            }
            7 => {
                if cursor.pos + 8 > data.len() {
                    bail!("Not enough bytes for f64");
                }
                let mut arr = [0u8; 8];
                arr.copy_from_slice(&data[cursor.pos..cursor.pos + 8]);
                let _v = f64::from_be_bytes(arr);
                cursor.pos += 8;
                bail!("f64 not supported for interior index cell");
            }
            8 => {
                *rowid = 0;
            }
            9 => {
                *rowid = 1;
            }
            10 | 11 => {
                bail!("Serial type {} is reserved and not supported", serial_type);
            }
            12 => {
                bail!("Empty blob not supported for interior index cell");
            }
            13..=255 if serial_type % 2 == 1 => {
                let text_len = ((serial_type - 13) / 2) as usize;
                if cursor.pos + text_len > data.len() {
                    bail!("Not enough bytes for text");
                }
                let bytes = &data[cursor.pos..cursor.pos + text_len];
                let s = String::from_utf8(bytes.to_vec())?;
                cursor.pos += text_len;
                *value = s;
            }
            12..=255 if serial_type % 2 == 0 => {
                let blob_len = ((serial_type - 12) / 2) as usize;
                if cursor.pos + blob_len > data.len() {
                    bail!("Not enough bytes for blob");
                }
                bail!("Blob serial type not supported for interior index cell");
            }
            _ => bail!("Unsupported serial type: {}", serial_type),
        }
        Ok(())
    }
}
