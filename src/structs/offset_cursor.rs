use crate::utils::decode_varint::decode_varint;
use anyhow::{bail, Result};

#[derive(Debug, Clone)]
pub struct OffsetCursor<'a> {
    data: &'a [u8],
    pub pos: usize,
}

impl<'a> OffsetCursor<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    pub fn decode_varint(&mut self) -> Result<(u64, usize)> {
        if self.pos >= self.data.len() {
            bail!(
                "OffsetCursor: decode_varint out of bounds (pos: {}, len: {})",
                self.pos,
                self.data.len()
            );
        }
        let (val, steps) = decode_varint(&self.data[self.pos..]);
        if self.pos + steps > self.data.len() {
            bail!(
                "OffsetCursor: decode_varint steps out of bounds (pos: {}, steps: {}, len: {})",
                self.pos,
                steps,
                self.data.len()
            );
        }
        self.pos += steps;
        Ok((val, steps))
    }

    pub fn advance(&mut self, n: usize) -> Result<()> {
        if self.pos + n > self.data.len() {
            bail!(
                "OffsetCursor: advance out of bounds (pos: {}, n: {}, len: {})",
                self.pos,
                n,
                self.data.len()
            );
        }
        self.pos += n;
        Ok(())
    }

    pub fn slice(&self, len: usize) -> Result<&'a [u8]> {
        if self.pos + len > self.data.len() {
            bail!(
                "OffsetCursor: slice out of bounds (pos: {}, len: {}, data.len: {})",
                self.pos,
                len,
                self.data.len()
            );
        }
        Ok(&self.data[self.pos..self.pos + len])
    }
}
