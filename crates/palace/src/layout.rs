use std::{fs, path::PathBuf};

fn paths() -> (PathBuf, PathBuf) {
    let package = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let root = package.parent().unwrap().parent().unwrap().to_path_buf();
    (package, root)
}

fn table_body<'a>(manifest: &'a str, header: &str) -> &'a str {
    let marker = format!("\n{header}\n");
    let start = manifest
        .find(&marker)
        .unwrap_or_else(|| panic!("missing {header}"))
        + marker.len();
    let rest = &manifest[start..];
    let end = rest.find("\n[").unwrap_or(rest.len());
    rest[..end].trim()
}

#[test]
fn workspace_matches_f1_floor() {
    assert_eq!(env!("CARGO_PKG_NAME"), "palace");
    assert_eq!(env!("CARGO_PKG_LICENSE"), "MIT OR Apache-2.0");
    assert_eq!(env!("CARGO_PKG_RUST_VERSION"), "1.91");

    let (package, root) = paths();
    let package_manifest = fs::read_to_string(package.join("Cargo.toml")).unwrap();
    assert!(package_manifest.contains("edition = \"2024\""));
    assert_eq!(
        table_body(&package_manifest, "[dependencies]"),
        "rusqlite = { version = \"0.43\", optional = true, features = [\"bundled\"] }"
    );
    assert_eq!(
        table_body(&package_manifest, "[dev-dependencies]"),
        "tempfile = \"3\"\nproptest = \"1.12\""
    );

    let workspace_manifest = fs::read_to_string(root.join("Cargo.toml")).unwrap();
    assert!(workspace_manifest.contains("resolver = \"3\""));
    assert!(workspace_manifest.contains("\"3\""));
    assert!(workspace_manifest.contains("\"crates/palace\""));
    for license in ["LICENSE-MIT", "LICENSE-APACHE"] {
        assert!(!fs::read(root.join(license)).unwrap().is_empty());
    }
}

#[test]
fn default_features_enable_sqlite_only() {
    assert!(cfg!(feature = "sqlite"));
    assert!(cfg!(not(feature = "postgres")));

    let (package, _) = paths();
    let manifest = fs::read_to_string(package.join("Cargo.toml")).unwrap();
    assert_eq!(
        table_body(&manifest, "[features]"),
        "default = [\"sqlite\"]\nsqlite = [\"dep:rusqlite\"]\npostgres = []"
    );
}

#[test]
fn ci_workflow_runs_cargo_test_on_rust_1_91() {
    let (_, root) = paths();
    let workflow =
        fs::read_to_string(root.join(".github/workflows/ci.yml")).expect("CI workflow must exist");
    for clause in [
        "pull_request:",
        "push:",
        "branches: [main]",
        "runs-on: ubuntu-latest",
        "uses: actions/checkout@v7",
        "uses: dtolnay/rust-toolchain@1.91",
        "run: cargo test",
    ] {
        assert!(workflow.contains(clause), "missing {clause}");
    }
    for forbidden in [
        "services:",
        "compose",
        "mix test",
        "elixir",
        "PALACE_TEST_POSTGRES_URL",
        "--features",
        "--all-features",
    ] {
        assert!(!workflow.contains(forbidden), "forbidden {forbidden}");
    }
}
