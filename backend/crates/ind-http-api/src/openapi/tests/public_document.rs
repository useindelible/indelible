use std::collections::BTreeSet;

use serde_json::Value;

use crate::openapi::{openapi_document, public_api_document};

const METHODS: [&str; 5] = ["get", "post", "put", "patch", "delete"];

fn operations(spec: &Value) -> Vec<(&str, &str, &Value)> {
    let mut found = Vec::new();
    for (path, item) in spec["paths"].as_object().unwrap() {
        for method in METHODS {
            if let Some(operation) = item.get(method) {
                found.push((path.as_str(), method, operation));
            }
        }
    }
    found
}

fn accepts_api_token(operation: &Value) -> bool {
    operation["security"].as_array().is_some_and(|options| {
        options
            .iter()
            .any(|option| option.get("api_token").is_some())
    })
}

fn collect_schema_refs(value: &Value, refs: &mut BTreeSet<String>) {
    match value {
        Value::Object(map) => {
            if let Some(name) = map
                .get("$ref")
                .and_then(Value::as_str)
                .and_then(|reference| reference.strip_prefix("#/components/schemas/"))
            {
                refs.insert(name.to_owned());
            }
            map.values()
                .for_each(|child| collect_schema_refs(child, refs));
        }
        Value::Array(items) => items
            .iter()
            .for_each(|child| collect_schema_refs(child, refs)),
        _ => {}
    }
}

#[test]
fn public_document_lists_exactly_the_token_operations() {
    let full = openapi_document().unwrap();
    let public = public_api_document().unwrap();

    let expected: BTreeSet<(&str, &str)> = operations(&full)
        .into_iter()
        .filter(|(_, _, operation)| accepts_api_token(operation))
        .map(|(path, method, _)| (path, method))
        .collect();
    let published: BTreeSet<(&str, &str)> = operations(&public)
        .into_iter()
        .map(|(path, method, _)| (path, method))
        .collect();

    assert!(!expected.is_empty());
    assert_eq!(published, expected);
    assert!(published.contains(&("/api/v1/tags", "get")));
    assert!(public["paths"].get("/api/v1/auth/login").is_none());
    assert!(public["paths"].get("/api/v1/me").is_none());
}

#[test]
fn public_document_authenticates_with_api_tokens_only() {
    let public = public_api_document().unwrap();

    let schemes: Vec<&String> = public["components"]["securitySchemes"]
        .as_object()
        .unwrap()
        .keys()
        .collect();
    assert_eq!(schemes, ["api_token"]);
    for (path, method, operation) in operations(&public) {
        assert_eq!(
            operation["security"],
            serde_json::json!([{ "api_token": [] }]),
            "{method} {path}"
        );
    }
    super::resource_permissions::validate_public_contract(&public);
}

#[test]
fn public_document_schemas_are_exactly_the_reachable_ones() {
    let public = public_api_document().unwrap();
    let schemas = public["components"]["schemas"].as_object().unwrap();

    let mut referenced = BTreeSet::new();
    collect_schema_refs(&public, &mut referenced);
    let published: BTreeSet<String> = schemas.keys().cloned().collect();

    assert_eq!(published, referenced);
}

#[test]
fn public_document_keeps_only_tags_in_use() {
    let public = public_api_document().unwrap();

    let used: BTreeSet<&str> = operations(&public)
        .into_iter()
        .flat_map(|(_, _, operation)| operation["tags"].as_array().unwrap().iter())
        .map(|tag| tag.as_str().unwrap())
        .collect();
    let declared: BTreeSet<&str> = public["tags"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tag| tag["name"].as_str().unwrap())
        .collect();

    assert!(declared.is_subset(&used), "unused tags: {declared:?}");
}

#[test]
fn every_operation_has_a_summary() {
    // The public document is cut from the full one, so this covers both: the API
    // reference and the comments on every generated client method.
    let full = openapi_document().unwrap();

    let missing: Vec<String> = operations(&full)
        .into_iter()
        .filter(|(_, _, operation)| {
            operation["summary"]
                .as_str()
                .is_none_or(|summary| summary.trim().is_empty())
        })
        .map(|(path, method, operation)| {
            let id = operation["operationId"]
                .as_str()
                .unwrap_or("<no operationId>");
            format!("{} {path} ({id})", method.to_uppercase())
        })
        .collect();

    assert!(
        missing.is_empty(),
        "operations without a summary:\n{}",
        missing.join("\n")
    );
}

#[test]
fn public_operations_say_which_permissions_they_need() {
    let public = public_api_document().unwrap();

    let unstated: Vec<String> = operations(&public)
        .into_iter()
        .filter(|(_, _, operation)| {
            let description = operation["description"].as_str().unwrap_or_default();
            operation["x-indelible-permissions"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .any(|permission| !description.contains(&format!("`{permission}`")))
        })
        .map(|(path, method, _)| format!("{} {path}", method.to_uppercase()))
        .collect();
    assert!(unstated.is_empty(), "{}", unstated.join("\n"));

    let tags = &public["paths"]["/api/v1/tags"]["get"]["description"];
    assert!(
        tags.as_str()
            .unwrap()
            .ends_with("Requires the `library:read` permission."),
        "{tags}"
    );
}

#[test]
fn documents_reference_paginated_items_instead_of_inlining_them() {
    for spec in [openapi_document().unwrap(), public_api_document().unwrap()] {
        let schemas = spec["components"]["schemas"].as_object().unwrap();
        let paginated: Vec<&String> = schemas
            .keys()
            .filter(|name| name.starts_with("PaginatedResponse_"))
            .collect();
        assert!(!paginated.is_empty());
        for name in paginated {
            let item = name.strip_prefix("PaginatedResponse_").unwrap();
            if schemas.contains_key(item) {
                assert_eq!(
                    schemas[name]["properties"]["data"]["items"]["$ref"],
                    format!("#/components/schemas/{item}"),
                    "{name}"
                );
            }
        }
    }
}

#[test]
fn the_committed_api_reference_matches_the_public_document() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../website/openapi/indelible.json"
    );
    let committed: Value = serde_json::from_str(
        &std::fs::read_to_string(path).expect("website/openapi/indelible.json is committed"),
    )
    .expect("the committed API document is JSON");

    assert!(
        committed == public_api_document().unwrap(),
        "website/openapi/indelible.json is out of date; run scripts/export-openapi.sh"
    );
}
