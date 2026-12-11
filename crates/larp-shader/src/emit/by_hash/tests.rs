use super::*;

const UNLISTED: u64 = 0xdead_beef_cafe_0002;
const END: u32 = 0xbf81_0000;
const MOVREL: u32 = 0x7e00_0000 | (0x43 << 9) | 256;

fn code(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}

fn compute(threads: u32, words: &[u32]) -> NativeProgram {
    NativeProgram {
        stage: HwStage::Cs,
        wave64: true,
        vgprs: 0,
        layout: Vec::new(),
        used: Vec::new(),
        io: StageIo::Cs(crate::native::ComputeIo { rsrc2: 0, threads: [threads, 1, 1] }),
        code: code(words),
    }
}

#[test]
fn feature_scan_follows_reachable_code_and_keeps_uncertain_dependencies() {
    let bvh = [0xf000_0000 | (0x67 << 18) | 1, 0];
    let plain = CodeFeatures::default();
    assert_eq!(gfx10::scan_features(&code(&[END, MOVREL, bvh[0], bvh[1]])), plain);
    assert_eq!(
        gfx10::scan_features(&code(&[MOVREL, END])),
        CodeFeatures { perm_or_indexed_vgpr: true, ..plain },
    );
    assert_eq!(
        gfx10::scan_features(&code(&[bvh[0], bvh[1], END])),
        CodeFeatures { bvh: true, ..plain },
    );
    assert_eq!(
        gfx10::scan_features(&code(&[0xbf80_0000, 0xbf82_fffe])),
        CodeFeatures { backward_branch: true, ..plain },
    );
    // The full IR decode can resolve a back edge after it sees subsequent instructions.
    let far_jump = code(&[0xbf84_0001, 0xbf82_0003, 0xbe82_1f00, 0x8002_ff02, (-8i32) as u32, 0xbe80_2002]);
    assert!(gfx10::decode(&far_jump).is_ok());
    assert_eq!(
        gfx10::scan_features(&far_jump),
        CodeFeatures { backward_branch: true, ..plain },
    );
    assert_eq!(gfx10::scan_features(&[]), CodeFeatures::ALL);
    assert_eq!(gfx10::scan_features(&[0, 1, 2]), CodeFeatures::ALL);
    assert_eq!(gfx10::scan_features(&code(&bvh[..1])), CodeFeatures::ALL);
}

#[test]
fn each_scoped_source_changes_only_keys_that_depend_on_it() {
    let plain = compute(32, &[END]);
    let group = compute(64, &[END]);
    let empty = CodeFeatures::default();
    let bvh = CodeFeatures { bvh: true, ..empty };
    let perm = CodeFeatures { perm_or_indexed_vgpr: true, ..empty };
    let looped = CodeFeatures { backward_branch: true, ..empty };
    let site = super::super::sites::program_hash(0).expect("a listed ray-query program");
    let pairs = WHOLE.iter().find(|e| e.1 == Rule::LanePairs).expect("lane-pair shader").0;
    let unrelated = (UNLISTED, &plain, false, empty);
    let cases = [
        unrelated,
        (site, &plain, false, empty),
        (ALIKE[0], &plain, false, empty),
        (UNLISTED, &group, true, empty),
        (pairs, &group, true, empty),
        (UNLISTED, &plain, false, bvh),
        (UNLISTED, &plain, false, perm),
        (UNLISTED, &plain, false, looped),
    ];
    let base = *ScopedDigests::current();
    let mutations: [(fn(&mut ScopedDigests) -> &mut [u8; 32], &[usize]); 8] = [
        (|s| &mut s.rayquery, &[1]),
        (|s| &mut s.sites_plan, &[1]),
        (|s| &mut s.alike, &[2]),
        (|s| &mut s.own_bits, &[3, 4]),
        (|s| &mut s.pairs, &[4]),
        (|s| &mut s.intersect, &[5]),
        (|s| &mut s.perm, &[6]),
        (|s| &mut s.counted, &[1, 7]),
    ];
    for (field, expected) in mutations {
        let mut edited = base;
        field(&mut edited)[0] ^= 0xff;
        for (i, &(hash, program, wave32, features)) in cases.iter().enumerate() {
            let key = |scoped| rules_digest(hash, Some(program), Rules::default(), &[], wave32, features, scoped);
            assert_eq!(key(&edited) != key(&base), expected.contains(&i), "program case {i}");
        }
    }
    assert_eq!(rules_for(b"not a shader container"), NO_RULES);
}

#[test]
fn amd_retry_includes_wave32_dependencies_and_keeps_other_keys() {
    let group = compute(64, &[END]);
    let small = compute(32, &[END]);
    let base = *ScopedDigests::current();
    let mut changed = base;
    changed.own_bits[0] ^= 0xff;
    let digest = |program, retry, scoped| {
        host_rules_digest(UNLISTED, Some(program), Rules::default(), &[], retry, scoped)
    };
    assert_eq!(digest(&group, false, &base), digest(&group, false, &changed));
    assert_ne!(digest(&group, true, &base), digest(&group, true, &changed));
    assert_eq!(digest(&small, false, &base), digest(&small, true, &base));
}

#[test]
fn instruction_dependencies_use_the_patched_program() {
    let program = compute(32, &[0xbf80_0000, END]);
    let base = *ScopedDigests::current();
    let mut changed = base;
    changed.perm[0] ^= 0xff;
    let digest = |patches, scoped| {
        host_rules_digest(UNLISTED, Some(&program), Rules::default(), patches, true, scoped)
    };
    assert_eq!(digest(&[], &base), digest(&[], &changed));
    assert_ne!(digest(&[(0, MOVREL)], &base), digest(&[(0, MOVREL)], &changed));
}

#[test]
fn bounded_scalar_reads_name_only_the_decoration_blur() {
    let hashes = [0xfd67_a8f1_ed9d_bd52, 0x99c7_7b68_6a2d_332c];
    assert_eq!(BOUNDED_SCALAR_READS, hashes);
    for hash in hashes {
        assert!(lowering_of(hash).bounded_scalar_reads);
        let p = compute(32, &[END]);
        let key = |h| rules_digest(h, Some(&p), Rules::default(), &[], false, CodeFeatures::default(), ScopedDigests::current());
        assert_ne!(key(hash), key(hash ^ 1));
        assert_eq!(key(hash ^ 1), NO_RULES);
    }
}

/// Each program once per table: of a hash [`TABLE`], [`WHOLE`] or [`OWN_BARRIERS`] names
/// twice only the first entry would be read, and a list that names one twice holds a copy
/// meant for another program. ([`CODE`] may hold several stretches of one program's code.)
/// The tables are grouped by program family, not sorted; lookups and [`rules_for`] do not
/// depend on the order.
#[test]
fn tables_name_each_program_once() {
    let tables: [(&str, Vec<u64>); 13] = [
        ("TABLE", TABLE.iter().map(|e| e.0).collect()),
        ("WHOLE", WHOLE.iter().map(|e| e.0).collect()),
        ("OWN_BARRIERS", OWN_BARRIERS.iter().map(|e| e.0).collect()),
        ("IDLE_LDS_READS", IDLE_LDS_READS.to_vec()),
        ("ALIKE", ALIKE.to_vec()),
        ("HALF_WAVE_LDS", HALF_WAVE_LDS.to_vec()),
        ("BATCHED_LANE_READS", BATCHED_LANE_READS.to_vec()),
        ("COUNTED_VIEWS", COUNTED_VIEWS.to_vec()),
        ("CHOSEN_SAMPLERS", CHOSEN_SAMPLERS.to_vec()),
        ("ORDERED_VIEWS", ORDERED_VIEWS.to_vec()),
        ("EXCHANGED_ADDS", EXCHANGED_ADDS.to_vec()),
        ("BOUNDED_SCALAR_READS", BOUNDED_SCALAR_READS.to_vec()),
        ("STRIPPED_GONE", STRIPPED_GONE.to_vec()),
    ];
    for (name, table) in tables {
        let mut seen = std::collections::HashSet::new();
        let twice: Vec<String> = table
            .iter()
            .filter(|&&h| !seen.insert(h))
            .map(|h| format!("{h:016x}"))
            .collect();
        assert!(twice.is_empty(), "{name} names {twice:?} more than once");
    }
}

/// Issue #2806: the shadow-mask atlas of the constant-cost local shadows is written and read
/// as `round(63 sqrt(v)) << 2 | min(class, 3)` by every program of it, so that the tiled
/// lighting's byte / 255 reads the visibility. The translated writers' rules store every value
/// above the class (shifting class-0 stores too), and no replacement of the atlas keeps the
/// console's `class << 6 | value`.
#[test]
fn shadow_atlas_keeps_the_visibility_in_the_high_bits() {
    // The rules of the two translated writers, in table order: e6ac855a4cddb16d
    // (ScreenSpaceOnlyCheckerboard) shifts the value it stores with class 0 and puts the
    // value above the class in the one it encodes; eb9a057a81d18c42 (ScreenSpaceOnlyFullRes)
    // shifts the value it stores with class 0, with the exec save it drops read from the one
    // it keeps.
    let text = |fnv: u64| -> Vec<String> {
        CODE.iter()
            .filter(|r| r.fnv == fnv)
            .flat_map(|r| {
                let mut bytes: Vec<u8> = r.words.iter().flat_map(|w| w.to_le_bytes()).collect();
                bytes.extend(0xBF81_0000u32.to_le_bytes()); // s_endpgm
                let insts = crate::gfx10::decode(&bytes).unwrap();
                insts[..insts.len() - 1]
                    .iter()
                    .map(|i| i.text(false))
                    .collect::<Vec<_>>()
            })
            .collect()
    };
    assert_eq!(
        text(0x342a_9848_c7dc_1377),
        [
            "s_and_b32 s39, s80, exec_lo",
            "s_mov_b32 s36, exec_lo",
            "v_fma_f32 v9, lit(0x427c0000), v9, 0.5",
            "v_cvt_u32_f32 v5, v9",
            "v_lshlrev_b32 v5, 2, v5",
            "v_lshl_or_b32 v6, v6, 2, v7",
        ]
    );
    assert_eq!(
        text(0x40c3_10aa_bce1_82f4),
        [
            "s_mov_b64 s[36:37], exec",
            "v_fma_f32 v5, lit(0x427c0000), v5, 0.5",
            "v_cvt_u32_f32 v5, v5",
            "v_lshlrev_b32 v5, 2, v5",
            "s_mov_b64 exec, s[36:37]",
        ]
    );

    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shaders/replace");
    for hash in [
        "96ccb14ef981fd85",
        "0e64f14fae060d04",
        "002e93a6cc2aa355",
        "07c93bfb77fecebb",
        "dbdbf36298727135",
        "b1eb5db361c10621",
        "c07823591d4c66c0",
    ] {
        let text = std::fs::read_to_string(dir.join(format!("{hash}.compute.hlsl"))).unwrap();
        let code: Vec<&str> = text
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect();
        let stores = code.iter().filter(|l| l.contains("mad(63.0f")).count();
        let ours = code
            .iter()
            .filter(|l| l.contains("mad(63.0f") && l.contains("<< 2u) |"));
        let ours = ours.count();
        assert!(
            stores > 0 && stores == ours,
            "{hash}: {ours} of {stores} stores ours"
        );
        let class_at_6 = code.iter().any(|l| l.contains(">> 6u) & 3u"));
        assert!(!class_at_6, "{hash} reads the class at bit 6");
    }
}

#[test]
fn jaxe_pixel_workarounds_copy_the_live_lane_mask() {
    for (fnv, expected) in [
        (0x0114_740c_fc2b_567d, "s_mov_b64 s[4:5], s[44:45]"),
        (0xc6c7_88c4_a9e3_a691, "s_mov_b64 s[4:5], s[52:53]"),
    ] {
        let rule = CODE.iter().find(|r| r.fnv == fnv).expect("pixel shader rule");
        assert!(rule.to <= rule.len && rule.from.is_multiple_of(4));
        assert_eq!(rule.to - rule.from, 4);
        let mut bytes = code(rule.words);
        bytes.extend(END.to_le_bytes());
        let instructions = gfx10::decode(&bytes).unwrap();
        assert_eq!(instructions.len(), 2);
        assert_eq!(instructions[0].text(false), expected);
    }
}
