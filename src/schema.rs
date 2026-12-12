use serde_json::Value;

const MANIFEST_SCHEMA: &str = include_str!("../schema/material-atlas-studio-v1.schema.json");

pub fn validate_manifest(manifest: &Value) -> Result<(), String> {
    let schema: Value = serde_json::from_str(MANIFEST_SCHEMA)
        .map_err(|error| format!("Bundled manifest schema is invalid JSON: {error}"))?;
    if schema["$schema"] != "https://json-schema.org/draft/2020-12/schema" {
        return Err("Bundled manifest schema uses an unsupported JSON Schema draft.".into());
    }
    check_supported_keywords(&schema, "$")?;
    validate(manifest, &schema, &schema, "$", 0)
}

fn check_supported_keywords(schema: &Value, path: &str) -> Result<(), String> {
    let object = schema
        .as_object()
        .ok_or_else(|| format!("{path}: schema must be an object"))?;
    for (key, value) in object {
        let child = format!("{path}.{key}");
        match key.as_str() {
            "$defs" | "properties" => {
                let children = value
                    .as_object()
                    .ok_or_else(|| format!("{child}: expected an object"))?;
                for (name, nested) in children {
                    check_supported_keywords(nested, &format!("{child}.{name}"))?;
                }
            }
            "items" => check_supported_keywords(value, &child)?,
            "additionalProperties" => {
                if !value.is_boolean() {
                    check_supported_keywords(value, &child)?;
                }
            }
            "$schema" | "title" | "description" | "$ref" => {
                if !value.is_string() {
                    return Err(format!("{child}: expected a string"));
                }
            }
            "type" => {
                if !value.is_string()
                    && !value
                        .as_array()
                        .is_some_and(|types| types.iter().all(Value::is_string))
                {
                    return Err(format!("{child}: expected a type or type array"));
                }
            }
            "required" | "enum" => {
                if !value.is_array() {
                    return Err(format!("{child}: expected an array"));
                }
            }
            "minimum" | "maximum" => {
                if !value.is_number() {
                    return Err(format!("{child}: expected a number"));
                }
            }
            "minLength" | "maxLength" | "minItems" => {
                if value.as_u64().is_none() {
                    return Err(format!("{child}: expected a nonnegative integer"));
                }
            }
            "const" => {}
            _ => return Err(format!("{child}: unsupported schema keyword")),
        }
    }
    Ok(())
}

fn matches_type(value: &Value, kind: &str) -> bool {
    match kind {
        "null" => value.is_null(),
        "boolean" => value.is_boolean(),
        "object" => value.is_object(),
        "array" => value.is_array(),
        "number" => value.is_number(),
        "integer" => value.as_number().is_some_and(|number| {
            number.is_i64()
                || number.is_u64()
                || number
                    .as_f64()
                    .is_some_and(|value| value.is_finite() && value.fract() == 0.0)
        }),
        "string" => value.is_string(),
        _ => false,
    }
}

fn validate(
    value: &Value,
    schema: &Value,
    root: &Value,
    path: &str,
    depth: usize,
) -> Result<(), String> {
    if depth > 64 {
        return Err(format!("{path}: schema reference depth exceeded"));
    }
    if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
        let pointer = reference
            .strip_prefix('#')
            .ok_or_else(|| format!("{path}: only local schema references are supported"))?;
        let target = root
            .pointer(pointer)
            .ok_or_else(|| format!("{path}: unknown schema reference {reference}"))?;
        validate(value, target, root, path, depth + 1)?;
    }
    if let Some(expected) = schema.get("type") {
        let valid = match expected {
            Value::String(kind) => matches_type(value, kind),
            Value::Array(kinds) => kinds
                .iter()
                .any(|kind| kind.as_str().is_some_and(|kind| matches_type(value, kind))),
            _ => false,
        };
        if !valid {
            return Err(format!("{path}: wrong JSON type; expected {expected}"));
        }
    }
    if let Some(expected) = schema.get("const")
        && value != expected
    {
        return Err(format!("{path}: expected {expected}"));
    }
    if let Some(choices) = schema.get("enum").and_then(Value::as_array)
        && !choices.contains(value)
    {
        return Err(format!("{path}: value is not in the allowed set"));
    }
    if let Some(number) = value.as_f64() {
        if let Some(minimum) = schema.get("minimum").and_then(Value::as_f64)
            && number < minimum
        {
            return Err(format!("{path}: value is below {minimum}"));
        }
        if let Some(maximum) = schema.get("maximum").and_then(Value::as_f64)
            && number > maximum
        {
            return Err(format!("{path}: value is above {maximum}"));
        }
    }
    if let Some(string) = value.as_str() {
        let length = string.chars().count() as u64;
        if let Some(minimum) = schema.get("minLength").and_then(Value::as_u64)
            && length < minimum
        {
            return Err(format!(
                "{path}: string is shorter than {minimum} characters"
            ));
        }
        if let Some(maximum) = schema.get("maxLength").and_then(Value::as_u64)
            && length > maximum
        {
            return Err(format!(
                "{path}: string is longer than {maximum} characters"
            ));
        }
    }
    if let Some(array) = value.as_array() {
        if let Some(minimum) = schema.get("minItems").and_then(Value::as_u64)
            && array.len() < minimum as usize
        {
            return Err(format!("{path}: array has fewer than {minimum} items"));
        }
        if let Some(item_schema) = schema.get("items") {
            for (index, item) in array.iter().enumerate() {
                validate(
                    item,
                    item_schema,
                    root,
                    &format!("{path}[{index}]"),
                    depth + 1,
                )?;
            }
        }
    }
    if let Some(object) = value.as_object() {
        if let Some(required) = schema.get("required").and_then(Value::as_array) {
            for name in required {
                let name = name
                    .as_str()
                    .ok_or_else(|| format!("{path}: invalid required property in schema"))?;
                if !object.contains_key(name) {
                    return Err(format!("{path}: missing required property {name}"));
                }
            }
        }
        let properties = schema.get("properties").and_then(Value::as_object);
        for (name, item) in object {
            if let Some(item_schema) = properties.and_then(|properties| properties.get(name)) {
                validate(
                    item,
                    item_schema,
                    root,
                    &format!("{path}.{name}"),
                    depth + 1,
                )?;
            } else if let Some(additional) = schema.get("additionalProperties") {
                if additional.as_bool() == Some(false) {
                    return Err(format!("{path}: unexpected property {name}"));
                }
                if additional.is_object() {
                    validate(item, additional, root, &format!("{path}.{name}"), depth + 1)?;
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_schema_rejects_bad_versions_and_missing_fields() {
        let schema: Value = serde_json::from_str(MANIFEST_SCHEMA).unwrap();
        check_supported_keywords(&schema, "$").unwrap();
        let incomplete = serde_json::json!({
            "schema": "material-atlas-studio/v1",
            "schema_version": 1
        });
        assert!(
            validate_manifest(&incomplete)
                .unwrap_err()
                .contains("missing required property")
        );
        let version = &schema["properties"]["schema_version"];
        assert!(
            validate(
                &serde_json::json!(2),
                version,
                &schema,
                "$.schema_version",
                0
            )
            .unwrap_err()
            .contains("expected 1")
        );
    }
}
