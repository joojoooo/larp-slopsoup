use super::*;

#[test]
fn shader_disk_cache_retranslates_only_entries_with_changed_rules() {
    use std::time::{SystemTime, UNIX_EPOCH};

    let unique = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("larp-shader-scoped-{}-{unique}", std::process::id()));
    std::fs::create_dir(&dir).expect("create isolated shader cache");
    let containers: [&[u8]; 4] = [b"ray query", b"alike", b"wave exchange", b"plain"];
    let base_rules = [[1u8; 32], [2u8; 32], [3u8; 32], [0u8; 32]];
    let build_digest = [0xaau8; 32];
    let pass = |rules: &[[u8; 32]; 4], build: &[u8; 32]| {
        // Reopening the cache ensures the hits come from disk.
        let cache = Cache::open(&dir).expect("open shader cache");
        let misses = AtomicU64::new(0);
        for (i, &container) in containers.iter().enumerate() {
            let tag = i as u8;
            let translation = cached(&cache, "shader.dxil", build, false, false, &rules[i], container, |_| {
                misses.fetch_add(1, Ordering::Relaxed);
                Ok(HostShader {
                    stage: HwStage::Cs,
                    dxil: vec![tag],
                    user_data: Vec::new(),
                    samplers: Vec::new(),
                    static_samplers: Vec::new(),
                    root_cbvs: Vec::new(),
                    root_srvs: Vec::new(),
                    root_uavs: Vec::new(),
                    root_indexed_views: Vec::new(),
                    half_views: Vec::new(),
                    half_accesses: 0,
                    lds_meetings: [0; 2],
                    constant_reads: Vec::new(),
                    slot_views: Vec::new(),
                })
            }).expect("read translation");
            assert_eq!(translation.dxil, [tag]);
        }
        misses.load(Ordering::Relaxed)
    };
    assert_eq!(pass(&base_rules, &build_digest), 4);
    assert_eq!(pass(&base_rules, &build_digest), 0);
    for scope in 0..3 {
        let mut edited = base_rules;
        edited[scope][0] ^= 0xff;
        assert_eq!(pass(&edited, &build_digest), 1);
        assert_eq!(pass(&edited, &build_digest), 0);
    }
    let changed_core = [0x55u8; 32];
    assert_eq!(pass(&base_rules, &changed_core), 4);
    assert_eq!(pass(&base_rules, &changed_core), 0);
    std::fs::remove_dir_all(dir).expect("remove isolated shader cache");
}

#[path = "../../../larp-shader/tests/page_boundaries/dispatch.rs"]
mod page_boundary;

#[test]
#[ignore = "requires D3D12 with shader model 6.6"]
fn page_boundary_shader_cache_replays_dispatch() {
    use larp_shader::emit;

    let host = page_boundary::boundary_host();
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("larp-shader-boundary-{}-{unique}", std::process::id()));
    let cache = Cache::open(&dir).expect("create empty shader cache");
    let lookup = |cache: &Cache, container: &[u8], translate: fn(&[u8]) -> Result<HostShader, String>| {
        let build = build();
        cached(
            cache,
            "shader.dxil",
            build,
            emit::host_uses_wave32(),
            emit::differs_by_diagnostics(container),
            &emit::rules_for(container),
            container,
            translate,
        )
        .expect("load shader translation")
    };

    let before = counts();
    page_boundary::resident_boundary_load(&host, |container| {
        lookup(&cache, container, |bytes| emit::translate(bytes).map_err(|e| e.to_string()))
    });
    assert_eq!(counts(), (before.0, before.1 + 1), "cold dispatch must translate");

    let cache = Cache::open(&dir).expect("reopen populated shader cache");
    page_boundary::resident_boundary_load(&host, |container| {
        lookup(&cache, container, |_| panic!("disk cache did not serve the translation"))
    });
    assert_eq!(counts(), (before.0 + 1, before.1 + 1), "warm dispatch must load from disk");
    std::fs::remove_dir_all(dir).expect("remove test shader cache");
}
