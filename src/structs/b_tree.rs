use anyhow::{bail, Result};

#[derive(Debug)]
pub enum BTreePageType {
    InteriorIndex,
    InteriorTable,
    LeafIndex,
    LeafTable,
}

impl BTreePageType {
    pub fn from_byte(byte: u8) -> Result<Self> {
        match byte {
            2 => Ok(BTreePageType::InteriorIndex),
            5 => Ok(BTreePageType::InteriorTable),
            10 => Ok(BTreePageType::LeafIndex),
            13 => Ok(BTreePageType::LeafTable),
            _ => bail!("Unknown B-tree page type: {}", byte),
        }
    }

    pub fn cell_pointer_offset(&self) -> usize {
        match self {
            BTreePageType::InteriorIndex | BTreePageType::InteriorTable => 12,
            BTreePageType::LeafIndex | BTreePageType::LeafTable => 8,
        }
    }
}
