use std::{env, fs, path::PathBuf};

fn main() {
    let manifest = "native/runtime_hevc.h";
    println!("cargo:rerun-if-changed={manifest}");
    if env::var_os("CARGO_FEATURE_RUNTIME_LOADER").is_none() {
        return;
    }

    let source = fs::read_to_string(manifest).expect("read HEVC runtime manifest");
    let mut packaged_paths = source.lines().filter_map(|line| {
        line.trim()
            .strip_prefix("#define CC_HEVC_PACKAGED_RUNTIME_DIR ")
    });
    let packaged = packaged_paths
        .next()
        .and_then(|value| value.trim().strip_prefix('"')?.strip_suffix('"'))
        .expect("expected HEVC packaged runtime directory");
    assert!(packaged_paths.next().is_none());
    assert!(
        packaged.starts_with('/')
            && packaged[1..].split('/').all(|part| {
                !matches!(part, "" | "." | "..")
                    && part
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_.+-".contains(&b))
            }),
        "expected a canonical absolute HEVC packaged runtime directory"
    );
    let mut lines = source.lines();
    assert!(lines.any(|line| line.trim() == "#define CC_HEVC_RUNTIME_LIBS(X) \\"));
    let mut rows = Vec::new();
    loop {
        let line = lines
            .next()
            .expect("unterminated HEVC runtime manifest")
            .trim();
        let (row, more) = match line.strip_suffix('\\') {
            Some(row) => (row.trim_end(), true),
            None => (line, false),
        };
        let name = row
            .strip_prefix("X(\"")
            .and_then(|s| s.strip_suffix("\")"))
            .expect("expected HEVC library row");
        assert!(
            name.starts_with("lib")
                && name.ends_with(".so")
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
        );
        assert!(!rows.contains(&name), "duplicate HEVC library");
        rows.push(name);
        if !more {
            break;
        }
    }
    assert_eq!(
        rows.len(),
        9,
        "matched HEVC closure must contain nine libraries"
    );
    let mut rust = format!(
        "pub(super) const HEVC_PACKAGED_RUNTIME_DIR: &CStr = c{packaged:?};\n\
         const HEVC_RUNTIME: [&CStr; HEVC_LIB_COUNT] = [\n"
    );
    for name in rows {
        rust.push_str(&format!("    c\"{name}\",\n"));
    }
    rust.push_str("];\n");
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("hevc_runtime.rs"),
        rust,
    )
    .expect("write HEVC runtime manifest");
}
