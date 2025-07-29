use crate::structs::b_tree::BTreePageType;

#[derive(Debug)]
pub struct Table {
    pub page_type: BTreePageType,
    pub first_freeblock_offset: u16,
    pub num_cells: u16,
    pub cell_content_area_offset: u16,
    pub num_fragmented_free_bytes: u8,
    pub right_most_pointer: Option<u32>,
    pub cell_pointers: Vec<u16>,
    pub rootpage_ptr: u64,
}

impl Table {
    pub fn from_bytes(data: &[u8], rootpage_ptr: u64) -> Self {
        let page_type = BTreePageType::from_byte(data[0]).unwrap_or(BTreePageType::LeafTable);

        let first_freeblock_offset = u16::from_be_bytes([data[1], data[2]]);
        let num_cells = u16::from_be_bytes([data[3], data[4]]);
        let cell_content_area_offset = u16::from_be_bytes([data[5], data[6]]);
        let num_fragmented_free_bytes = data[7];

        let right_most_pointer = match page_type {
            BTreePageType::InteriorIndex | BTreePageType::InteriorTable => {
                Some(u32::from_be_bytes([data[8], data[9], data[10], data[11]]))
            }
            _ => None,
        };

        // Cell pointer array offset
        let mut cell_cursor = page_type.cell_pointer_offset();

        // Parse cell pointers
        let mut cell_pointers = Vec::with_capacity(num_cells as usize);
        for _ in 0..num_cells {
            let offset = u16::from_be_bytes([data[cell_cursor], data[cell_cursor + 1]]);
            cell_pointers.push(offset);
            cell_cursor += 2;
        }

        Table {
            page_type,
            first_freeblock_offset,
            num_cells,
            cell_content_area_offset,
            num_fragmented_free_bytes,
            right_most_pointer,
            cell_pointers,
            rootpage_ptr,
        }
    }
}
