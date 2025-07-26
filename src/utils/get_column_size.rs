use anyhow::{bail, Result};

pub fn get_column_size(serial_type: u64) -> Result<usize> {
    Ok(match serial_type {
        0 => 0,
        1 => 1,
        2 => 2,
        3 => 3,
        4 => 4,
        5 => 6,
        6 => 8,
        7 => 8,
        8 | 9 => 0,
        12 => 0,
        n if n >= 13 => ((n - 13) / 2) as usize,
        _ => bail!("Unknown serial type {}", serial_type),
    })
}
