use crate::utils::decode_varint::decode_varint;

#[derive(Debug, Clone)]
pub struct OffsetCursor<'a> {
    data: &'a [u8],
    pub pos: usize,
}

impl<'a> OffsetCursor<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }
    pub fn decode_varint(&mut self) -> (u64, usize) {
        let (val, steps) = decode_varint(&self.data[self.pos..]);
        self.pos += steps;
        (val, steps)
    }
    pub fn advance(&mut self, n: usize) {
        self.pos += n;
    }
    pub fn slice(&self, len: usize) -> &'a [u8] {
        &self.data[self.pos..self.pos + len]
    }
}
