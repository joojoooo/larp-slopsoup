//! Every translator source belongs to exactly one cache-key category.
//!
//! Here, not in `src/`: `lib.rs` is among the sources, and a test added to
//! it would change the key of every kept translation.

use std::path::{Path, PathBuf};

/// What a file of data entries begins with (`emit/by_hash/`, and
/// `emit/sites/table.rs`): each program's key takes its own entries, not
/// the translator's.
const DATA_ENTRIES: &str = "// The entries of ";

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn test_only(path: &Path) -> bool {
    let parent = path.parent().unwrap();
    let name = path.file_stem().unwrap().to_string_lossy();
    let declaration = format!("mod {name};");
    let module = parent.join("mod.rs");
    let module = if module.is_file() { module } else { parent.with_extension("rs") };
    std::fs::read_to_string(module).is_ok_and(|text| {
        let mut lines = text.lines().map(str::trim).peekable();
        while let Some(line) = lines.next() {
            if line == "#[cfg(test)]" && lines.peek() == Some(&declaration.as_str()) {
                return true;
            }
        }
        false
    })
}

#[test]
fn each_source_has_one_cache_key_category() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    files.sort();
    let lists = [larp_shader::sources(), larp_shader::scoped_sources(), larp_shader::aux_sources()];
    let mut counts = [0usize; 3];
    let mut missing = Vec::new();
    for path in &files {
        let text = std::fs::read_to_string(path).unwrap();
        let name = path
            .strip_prefix(&src)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        let matches = lists.map(|list| list.iter().filter(|&&s| s == text).count());
        let registered: usize = matches.iter().sum();
        let data = text.starts_with(DATA_ENTRIES);
        if data {
            assert!(name.starts_with("emit/by_hash/") || name == "emit/sites/table.rs", "{name}: unexpected data table");
        }
        if data || test_only(path) {
            assert_eq!(registered, 0, "{name}: data or test source in a cache-key list");
            continue;
        }
        if registered == 0 {
            missing.push(name);
        } else {
            assert_eq!(registered, 1, "{name}: repeated across cache-key lists");
            for (count, actual) in counts.iter_mut().zip(matches) {
                *count += actual;
            }
        }
    }
    assert!(
        missing.is_empty(),
        "sources missing from the cache-key lists: {missing:?}"
    );
    assert_eq!(
        counts,
        lists.map(|list| list.len()),
        "each list entry must match exactly one source file"
    );
}

#[test]
fn exclusions_keep_branch_specific_translator_code_in_the_common_key() {
    let sources = larp_shader::sources();
    for code in [include_str!("../src/emit/dof.rs"), include_str!("../src/emit/lower/fp16.rs")] {
        assert!(sources.contains(&code));
    }
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    assert!(test_only(&src.join("emit/buffer_tests.rs")));
    assert!(test_only(&src.join("emit/by_hash/tests.rs")));
}
