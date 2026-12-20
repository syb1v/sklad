use std::fs;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("workspace root")
}

#[test]
fn version_is_consistent_across_files() {
    let root = root();
    let version = fs::read_to_string(root.join("VERSION"))
        .expect("VERSION")
        .trim()
        .to_owned();
    assert_eq!(version, env!("CARGO_PKG_VERSION"));

    let changelog = fs::read_to_string(root.join("CHANGELOG.md")).expect("CHANGELOG");
    assert!(
        changelog.contains(&format!("## [{version}]")),
        "CHANGELOG has no entry for {version}"
    );

    let cargo = fs::read_to_string(root.join("Cargo.toml")).expect("Cargo.toml");
    assert!(
        cargo.contains(&format!("version = \"{version}\"")),
        "workspace version differs from VERSION"
    );

    let web = fs::read_to_string(root.join("apps/web/package.json")).expect("web package.json");
    assert!(
        web.contains(&format!("\"version\": \"{version}\"")),
        "web package version differs from VERSION"
    );

    let tauri = fs::read_to_string(root.join("apps/desktop/src-tauri/tauri.conf.json"))
        .expect("tauri.conf.json");
    assert!(
        tauri.contains(&format!("\"version\": \"{version}\"")),
        "Tauri config version differs from VERSION"
    );
}
