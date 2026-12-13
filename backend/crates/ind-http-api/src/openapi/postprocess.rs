use std::collections::BTreeSet;

use serde_json::{Map, Value, json};

const METHODS: [&str; 8] = [
    "get", "put", "post", "delete", "options", "head", "patch", "trace",
];
const SCHEMA_REF_PREFIX: &str = "#/components/schemas/";
const API_TOKEN_SCHEME: &str = "api_token";
const PERMISSIONS_EXTENSION: &str = "x-indelible-permissions";

/// utoipa inlines generic type parameters, so every `PaginatedResponse_Foo`
/// carries a copy of `Foo` that client generators emit as a second class.
/// Point those items back at the standalone schema.
pub(super) fn dedup_paginated_data_items(spec: &mut Value) {
    let Some(schemas) = spec
        .pointer_mut("/components/schemas")
        .and_then(Value::as_object_mut)
    else {
        return;
    };

    let paginated: Vec<(String, String)> = schemas
        .keys()
        .filter_map(|key| {
            let item = key.strip_prefix("PaginatedResponse_")?;
            schemas
                .contains_key(item)
                .then(|| (key.clone(), item.to_owned()))
        })
        .collect();

    for (key, item) in paginated {
        let Some(items) = schemas
            .get_mut(&key)
            .and_then(|schema| schema.pointer_mut("/properties/data/items"))
        else {
            continue;
        };
        if items.get("$ref").is_none() {
            *items = json!({ "$ref": format!("{SCHEMA_REF_PREFIX}{item}") });
        }
    }
}

/// Reduces the document to what an API-token client can call: operations that
/// accept a token, the schemas they reach, and the tags they use.
pub(super) fn retain_token_operations(spec: &mut Value) {
    if let Some(paths) = spec.get_mut("paths").and_then(Value::as_object_mut) {
        for item in paths.values_mut().filter_map(Value::as_object_mut) {
            retain_token_methods(item);
        }
        paths.retain(|_, item| METHODS.iter().any(|method| item.get(method).is_some()));
    }

    if let Some(schemes) = spec
        .pointer_mut("/components/securitySchemes")
        .and_then(Value::as_object_mut)
    {
        schemes.retain(|name, _| name == API_TOKEN_SCHEME);
    }

    let reachable = reachable_schemas(spec);
    if let Some(schemas) = spec
        .pointer_mut("/components/schemas")
        .and_then(Value::as_object_mut)
    {
        schemas.retain(|name, _| reachable.contains(name));
    }

    let used_tags = used_tags(spec);
    if let Some(tags) = spec.get_mut("tags").and_then(Value::as_array_mut) {
        tags.retain(|tag| {
            tag.get("name")
                .and_then(Value::as_str)
                .is_some_and(|name| used_tags.contains(name))
        });
    }
}

fn retain_token_methods(item: &mut Map<String, Value>) {
    for method in METHODS {
        let accepts_token = item
            .get(method)
            .and_then(|operation| operation.get("security"))
            .and_then(Value::as_array)
            .is_some_and(|options| {
                options
                    .iter()
                    .any(|option| option.get(API_TOKEN_SCHEME).is_some())
            });
        if !accepts_token {
            item.remove(method);
        } else if let Some(operation) = item.get_mut(method).and_then(Value::as_object_mut) {
            operation.insert("security".to_owned(), json!([{ API_TOKEN_SCHEME: [] }]));
            describe_permissions(operation);
        }
    }
}

/// States the permissions an operation needs in its description. They are carried in an
/// extension field that reference renderers do not show, and a reader choosing what to
/// grant a token has to be able to see them.
fn describe_permissions(operation: &mut Map<String, Value>) {
    let permissions: Vec<String> = operation
        .get(PERMISSIONS_EXTENSION)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|permission| format!("`{permission}`"))
        .collect();
    let requirement = match permissions.as_slice() {
        [] => return,
        [only] => format!("Requires the {only} permission."),
        [rest @ .., last] => format!("Requires the {} and {last} permissions.", rest.join(", ")),
    };
    let description = match operation.get("description").and_then(Value::as_str) {
        Some(existing) if !existing.trim().is_empty() => format!("{existing}\n\n{requirement}"),
        _ => requirement,
    };
    operation.insert("description".to_owned(), Value::String(description));
}

fn reachable_schemas(spec: &Value) -> BTreeSet<String> {
    let schemas = spec
        .pointer("/components/schemas")
        .and_then(Value::as_object);

    let mut pending = Vec::new();
    if let Some(root) = spec.as_object() {
        for (key, value) in root {
            if key == "components" {
                let other_components = value
                    .as_object()
                    .into_iter()
                    .flatten()
                    .filter(|(section, _)| section.as_str() != "schemas");
                for (_, section) in other_components {
                    collect_schema_refs(section, &mut pending);
                }
            } else {
                collect_schema_refs(value, &mut pending);
            }
        }
    }

    let mut reachable = BTreeSet::new();
    while let Some(name) = pending.pop() {
        if !reachable.insert(name.clone()) {
            continue;
        }
        if let Some(schema) = schemas.and_then(|schemas| schemas.get(&name)) {
            collect_schema_refs(schema, &mut pending);
        }
    }
    reachable
}

fn collect_schema_refs(value: &Value, refs: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            if let Some(name) = map
                .get("$ref")
                .and_then(Value::as_str)
                .and_then(|reference| reference.strip_prefix(SCHEMA_REF_PREFIX))
            {
                refs.push(name.to_owned());
            }
            for child in map.values() {
                collect_schema_refs(child, refs);
            }
        }
        Value::Array(items) => {
            for child in items {
                collect_schema_refs(child, refs);
            }
        }
        _ => {}
    }
}

fn used_tags(spec: &Value) -> BTreeSet<String> {
    spec.get("paths")
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(|paths| paths.values())
        .flat_map(|item| METHODS.iter().filter_map(|method| item.get(*method)))
        .filter_map(|operation| operation.get("tags").and_then(Value::as_array))
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}
