//! Compare the live Laravel route registry against the versioned public API
//! contract, including API actions that are rarely reached from the UI.
use layercove_rs::application;
use serde_json::Value;
use std::collections::BTreeSet;

fn shape(path: &str) -> String {
    static RE: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"\{[^}]+\}").unwrap());
    RE.replace_all(path.trim_end_matches('/'), "{}")
        .into_owned()
}

#[test]
fn application_registers_the_versioned_api() {
    let contract: Value = serde_json::from_str(include_str!("../openapi.json")).unwrap();
    let mut expected = BTreeSet::new();
    for (path, item) in contract["paths"].as_object().unwrap() {
        if !path.starts_with("/api/v1/") {
            continue;
        }
        for method in item.as_object().unwrap().keys() {
            if matches!(
                method.as_str(),
                "get" | "put" | "post" | "delete" | "options" | "head" | "patch" | "trace"
            ) {
                expected.insert((method.to_uppercase(), shape(path)));
            }
        }
    }
    let app = application().unwrap();
    let mut actual = BTreeSet::new();
    for route in app.routes().iter() {
        for method in &route.methods {
            actual.insert((method.to_uppercase(), shape(&route.uri)));
        }
    }
    assert!(expected.contains(&("GET".into(), "/api/v1/auth/status".into())));
    let missing = expected.difference(&actual).collect::<Vec<_>>();
    assert!(missing.is_empty(), "Missing API actions: {missing:#?}");
}
