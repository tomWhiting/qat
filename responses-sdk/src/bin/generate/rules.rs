//! Keep the pinned validation vocabulary. Treat properties as user keys,
//! including names such as "description" that are also schema keywords.
use super::*;

pub fn project(value: &Json) -> Json {
    if let Json::Bool(_) = value {
        return value.clone();
    }
    Json::Object(
        obj(value)
            .iter()
            .filter_map(|(key, v)| {
                let projected = match key.as_str() {
                    "properties" | "dependentSchemas" => Json::Object(
                        obj(v)
                            .iter()
                            .map(|(key, child)| (key.clone(), project(child)))
                            .collect(),
                    ),
                    "allOf" | "anyOf" | "oneOf" => {
                        Json::Array(v.as_array().unwrap().iter().map(project).collect())
                    }
                    "items"
                    | "contains"
                    | "propertyNames"
                    | "additionalProperties"
                    | "not"
                    | "if"
                    | "then"
                    | "else" => project(v),
                    "type" | "$ref" | "enum" | "const" | "minimum" | "maximum"
                    | "exclusiveMinimum" | "minLength" | "maxLength" | "minItems" | "maxItems"
                    | "maxProperties" | "pattern" | "required" | "uniqueItems" => v.clone(),
                    "description" | "title" | "example" | "examples" | "deprecated" | "default"
                    | "readOnly" | "format" | "discriminator" => return None,
                    k if k.starts_with("x-") => return None,
                    unknown => panic!("unhandled schema keyword {unknown}"),
                };
                Some((key.clone(), projected))
            })
            .collect(),
    )
}
