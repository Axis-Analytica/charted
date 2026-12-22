//! `.cargo/config.toml` writes DuckDB's version into the rpaths that development builds
//! load the library through, and the build and release scripts read it from there. A
//! `duckdb` update that changes the library must change it too.

#[test]
fn cargo_config_names_the_linked_library() {
    let db = duckdb::Connection::open_in_memory().unwrap();
    let version: String = db.query_row("SELECT version()", [], |r| r.get(0)).unwrap();
    let config = include_str!("../../../.cargo/config.toml");
    let named: Vec<&str> = config
        .lines()
        .filter(|line| line.starts_with("rustflags"))
        .filter_map(|line| line.split_once("/duckdb-download/"))
        .map(|(_, rest)| rest.split(['/', ':', '"']).nth(1).unwrap())
        .collect();
    assert_eq!(named, [version.as_str(); 4]);
}
