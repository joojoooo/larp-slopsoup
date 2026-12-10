use larp_formats::bcpack::{Tables, decode};

#[test]
fn decodes_a_complete_bc1_block_with_eight_active_lanes() {
    let tables = Tables::builtin().unwrap();
    let widths = [7u8, 7, 4, 5, 4, 4, 5, 4, 7, 7, 7, 7];
    // Each header selects model 64. Symbol zero has frequency 2047, so this
    // state emits zero and lands at the fragment boundary (2^24).
    let headers = widths.map(|width| (width - 4) << 6);
    let state = 0x2004_0005u32.to_be_bytes();
    let mut src = Vec::new();
    for group in headers.chunks(8) {
        src.extend_from_slice(group);
        src.extend(std::iter::repeat_n(4, group.len())); // five payload bytes
        for byte in state {
            src.extend(std::iter::repeat_n(byte, group.len()));
        }
        // The lanes prefetch a byte before parking at their fragment boundary.
        src.extend(std::iter::repeat_n(0, group.len()));
    }

    let mut block = [0xff; 8];
    decode(1, &src, &mut block, &tables).unwrap();
    // Zero endpoints and equal index residuals, repacked as BC1.
    assert_eq!(block, [0, 0, 0, 0, 0xaa, 0xaa, 0xaa, 0xaa]);
}
