use serde_json::Value;
use std::{env, fs, path::PathBuf};

fn read(name: &str) -> Value {
    println!("cargo:rerun-if-changed=../{name}.json");
    let source = fs::read_to_string(format!("../{name}.json")).expect("Studio catalog");
    serde_json::from_str(&source).expect("catalog JSON")
}

fn rows(list: &Value) -> Vec<(&str, &str, &str)> {
    list.as_array()
        .expect("catalog rows")
        .iter()
        .map(|r| {
            let field = |key: &str| r[key].as_str().expect("catalog field");
            (field("id"), field("label"), field("description"))
        })
        .collect()
}

// Only enum identifiers go into source as tokens. All user-facing strings
// are escaped as literals, including the SVG path and route aliases.
fn navigation() -> String {
    use std::fmt::Write;

    let catalog = read("navigation");
    let mut code = String::from("tools! {\n");
    for tool in catalog.as_array().expect("tool list") {
        let field = |key: &str| tool[key].as_str().expect("tool field");
        let tab = field("tab");
        assert!(tab.bytes().all(|b| b.is_ascii_alphanumeric()));
        let shortcut: char = field("shortcut").parse().expect("one shortcut key");
        let aliases: Vec<&str> = tool["aliases"]
            .as_array()
            .expect("tool aliases")
            .iter()
            .map(|alias| alias.as_str().expect("tool alias"))
            .collect();
        writeln!(
            code,
            "{tab}, {:?}, {:?}, {:?}, {:?}, {shortcut:?}, {:?}, {aliases:?};",
            field("group"),
            field("id"),
            field("title"),
            field("help"),
            field("icon")
        )
        .unwrap();
    }
    code + "}\n"
}

fn main() {
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(output.join("navigation.rs"), navigation()).unwrap();
    let editions = read("editions");
    let entries = rows(&editions);
    let ids: Vec<_> = entries.iter().map(|e| e.0).collect();
    let n = entries.len();
    let source = format!(
        "const EDITIONS: [&str; {n}] = {ids:?};\nconst EDITION_INFO: [(&str, &str, &str); {n}] = {entries:?};"
    );
    fs::write(output.join("editions.rs"), source).unwrap();

    let catalog = read("stages");
    let stages = rows(&catalog["stages"]);
    let actor_packs: Vec<_> = catalog["actorPacks"]
        .as_array()
        .expect("actor pack groups")
        .iter()
        .map(|v| v.as_str().expect("actor group"))
        .collect();
    let assets: Vec<_> = catalog["assets"]
        .as_object()
        .expect("artwork groups")
        .iter()
        .map(|(key, value)| (key, value.as_str().expect("group label")))
        .collect();
    let source = format!(
        "const STAGES: &[(&str, &str, &str)] = &{stages:?};\nconst ASSETS: &[(&str, &str)] = &{assets:?};\nconst ACTOR_PACKS: &[&str] = &{actor_packs:?};"
    );
    fs::write(output.join("stages.rs"), source).unwrap();
}
