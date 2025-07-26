pub fn decode_varint(data: &[u8]) -> (u64, usize) {
    let mut value = 0u64;
    let mut i = 0;
    while i < data.len() && i < 9 {
        if i == 8 {
            value = (value << 8) | data[i] as u64;
            return (value, i + 1);
        } else {
            value = (value << 7) | (data[i] & 0x7F) as u64;
            if (data[i] & 0x80) == 0 {
                return (value, i + 1);
            }
        }
        i += 1;
    }
    (value, i)
}
