use super::*;

fn routes(rows: &[u32], cb_shader_mask: u32, slots: &[u8]) -> [Option<usize>; 8] {
    let stage = StageIo::Ps {
        inputs: vec![],
        input_addr: 0,
        db_shader_control: 0,
        cb_shader_mask,
        patches: vec![],
    };
    // Put a non-color element first so an element ID cannot be mistaken for a row.
    let output = |kind, row: Option<u32>| SigElement {
        name: String::new(), index: row.unwrap_or(0), kind, comp: 9, interp: 0,
        row, col: 0, cols: 4, usage: 0, half: false,
    };
    let outputs: Vec<_> = std::iter::once(output(17, None))
        .chain(rows.iter().map(|&row| output(16, Some(row))))
        .collect();
    let exports: Vec<_> = slots.iter().copied().map(Target::Color)
        .chain([Target::Depth, Target::Null])
        .map(|target| Export {
            site: (0, 0), target, values: [None; 4], compressed: false, done: false,
        })
        .collect();
    color_outputs(&stage, &outputs, &exports)
}

#[test]
fn compact_and_direct_exports_for_every_target_mask() {
    for mask in 0u16..256 {
        // Deliberately reverse the signature and instruction order. Only the
        // hardware slot number and the logical target's row determine routing.
        let rows: Vec<u32> = (0..8).rev().filter(|r| mask & (1 << r) != 0).collect();
        let channels = rows.iter().fold(0, |m, r| m | (0x5 << (4 * r)));
        let count = rows.len();
        let dense: Vec<_> = (0..count as u8).rev().collect();
        let direct: Vec<_> = rows.iter().map(|&row| row as u8).collect();
        let compact_routes = routes(&rows, channels, &dense);
        let direct_routes = routes(&rows, channels, &direct);
        for (n, &row) in rows.iter().rev().enumerate() {
            assert_eq!(compact_routes[n], Some(count - n), "compact {mask:#x}");
            assert_eq!(direct_routes[row as usize], Some(count - n), "direct {mask:#x}");
        }
    }
}

#[test]
fn ambiguous_exports_keep_direct_rows() {
    let rows = [0, 2, 4];
    for (mask, slots) in [(0xf0f0f, &[0, 2][..]), (0xf000f0f, &[0, 1, 2])] {
        let map = routes(&rows, mask, slots);
        assert_eq!(map, [Some(1), None, Some(2), None, Some(3), None, None, None]);
    }
    // A dual-source PS exposes two output semantics for one blended attachment.
    assert_eq!(&routes(&[0, 1], 0xf, &[0, 1])[..2], &[Some(1), Some(2)]);
}

#[test]
fn repeated_exports_and_declared_but_disabled_rows() {
    let map = routes(&[0, 1, 2, 3, 4], 0xf0f0f, &[2, 0, 1, 2]);
    assert_eq!(&map[..3], &[Some(1), Some(3), Some(5)]);
}
