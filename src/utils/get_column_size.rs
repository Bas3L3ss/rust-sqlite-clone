use anyhow::{bail, Result};

pub fn get_column_size(serial_type: u64) -> Result<usize> {
    Ok(match serial_type {
        0 => 0,     // NULL
        1 => 1,     // 8-bit int
        2 => 2,     // 16-bit int
        3 => 3,     // 24-bit int
        4 => 4,     // 32-bit int
        5 => 6,     // 48-bit int
        6 => 8,     // 64-bit int
        7 => 8,     // IEEE float
        8 | 9 => 0, // Integer constants 0 and 1
        10 | 11 => {
            bail!("Reserved serial types (10 or 11) should not appear")
        }
        n if n >= 12 => ((n - if n % 2 == 0 { 12 } else { 13 }) / 2) as usize, // BLOB or TEXT
        _ => bail!("Unknown serial type {}", serial_type),
    })
}
