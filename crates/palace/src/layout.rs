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
        "rusqlite = { version = \"0.43\", optional = true, features = [\"bundled\"] }\n\
         postgres = { version = \"0.19\", optional = true }\n\
         r2d2 = { version = \"0.8\", optional = true }\n\
         r2d2_postgres = { version = \"0.18\", optional = true }\n\
         serde = { version = \"1.0.230\", features = [\"derive\"] }\n\
         serde_json = \"1.0.154\"\n\
         base64 = \"0.23.1\""
    );
    assert_eq!(
        table_body(&package_manifest, "[dev-dependencies]"),
        "tempfile = \"3\"\nproptest = \"1.12\"\npalace = { path = \".\", features = [\"postgres\"] }\npostgres = { version = \"0.19\" }"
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
    // The self dev-dependency enables `postgres` for the `cargo test` build, unlike
    // `cargo build`'s default, which stays SQLite-only per the manifest assertion below.
    assert!(cfg!(feature = "sqlite") && cfg!(feature = "postgres"));

    let (package, _) = paths();
    let manifest = fs::read_to_string(package.join("Cargo.toml")).unwrap();
    assert_eq!(
        table_body(&manifest, "[features]"),
        "default = [\"sqlite\"]\nsqlite = [\"dep:rusqlite\"]\npostgres = [\"dep:postgres\", \"dep:r2d2\", \"dep:r2d2_postgres\"]"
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
    for required in ["compose", "PALACE_TEST_POSTGRES_URL"] {
        assert!(workflow.contains(required), "missing {required}");
    }
    for forbidden in ["services:", "mix test", "elixir", "--features", "--all-features"] {
        assert!(!workflow.contains(forbidden), "forbidden {forbidden}");
    }

    let compose = fs::read_to_string(root.join("compose.yaml")).expect("compose.yaml must exist");
    assert!(compose.contains("image: postgres:16"));
}

#[test]
fn compose_file_pins_postgres_16() {
    let (_, root) = paths();
    let compose = fs::read_to_string(root.join("compose.yaml")).expect("compose.yaml must exist");
    assert!(compose.contains("image: postgres:16"));
}

#[test]
fn contributing_explains_postgres_tests() {
    let (_, root) = paths();
    let contributing =
        fs::read_to_string(root.join("CONTRIBUTING.md")).expect("CONTRIBUTING.md must exist");
    for clause in ["compose.yaml", "PALACE_TEST_POSTGRES_URL", "cargo test"] {
        assert!(contributing.contains(clause), "missing {clause}");
    }
}

#[test]
fn maestro_test_command_is_cargo_test() {
    let (_, root) = paths();
    let config =
        fs::read_to_string(root.join(".maestro/config.yml")).expect(".maestro/config.yml must exist");
    assert!(config.contains("test_command: cargo test"));
}
