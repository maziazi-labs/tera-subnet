//! `gen-schema`: write the JSON Schemas of the wire types into `docs/reference/`.
//!
//! The schemas come from the Rust types of `tera-core` with `schemars` (Dokumentasi.md
//! section 5.1). `--check` compares the committed files with the generated ones and fails when
//! they differ, so a change of a wire type cannot land without its schema.

use std::path::Path;

use schemars::{JsonSchema, SchemaGenerator};
use serde_json::{Map, Value};

use tera_core::error::ErrorCode;
use tera_core::wire::{
    ErrorEnvelope, Ident, IndexColumn, IndexMethod, IndexSpec, Limits, NullsOrder, Opclass,
    OptimizeRequest, OptimizeResponse, ParamSpec, PgType, ResultOrder, SchemaVersion, Solution,
    SortOrder,
};

use crate::Failure;

/// The file the schemas live in, relative to the root of the repository.
pub const WIRE_SCHEMA_PATH: &str = "docs/reference/wire.schema.json";

/// The identifier the schema document carries.
const WIRE_SCHEMA_ID: &str =
    "https://github.com/maziazi-labs/tera-subnet/blob/main/docs/reference/wire.schema.json";

/// Collects the root types of one document and the definitions they share.
struct Schemas {
    generator: SchemaGenerator,
    roots: Map<String, Value>,
    extra: Map<String, Value>,
}

impl Schemas {
    fn new() -> Self {
        Self {
            generator: SchemaGenerator::default(),
            roots: Map::new(),
            extra: Map::new(),
        }
    }

    /// Add one root type to the document.
    fn add<T: JsonSchema>(&mut self, name: &str) {
        let schema = self.generator.root_schema_for::<T>();
        let mut value = schema.to_value();
        let Some(object) = value.as_object_mut() else {
            return;
        };
        if let Some(Value::Object(nested)) = object.remove("$defs") {
            for (key, definition) in nested {
                self.extra.entry(key).or_insert(definition);
            }
        }
        object.remove("$schema");
        if !self.generator.definitions().contains_key(name) {
            self.generator
                .definitions_mut()
                .insert(name.to_string(), value);
        }
        let mut root = Map::new();
        root.insert("$ref".to_string(), Value::String(format!("#/$defs/{name}")));
        self.roots.insert(name.to_string(), Value::Object(root));
    }

    /// The document of the collected types.
    fn finish(mut self, title: &str, description: &str, id: &str) -> Value {
        let mut definitions = self.generator.take_definitions(false);
        for (key, definition) in self.extra {
            definitions.entry(key).or_insert(definition);
        }
        let mut document = Map::new();
        document.insert(
            "$schema".to_string(),
            Value::String(schemars::consts::meta_schemas::DRAFT2020_12.to_string()),
        );
        document.insert("$id".to_string(), Value::String(id.to_string()));
        document.insert("title".to_string(), Value::String(title.to_string()));
        document.insert(
            "description".to_string(),
            Value::String(description.to_string()),
        );
        document.insert("type".to_string(), Value::String("object".to_string()));
        document.insert("properties".to_string(), Value::Object(self.roots));
        document.insert("additionalProperties".to_string(), Value::Bool(false));
        document.insert("$defs".to_string(), Value::Object(definitions));
        Value::Object(document)
    }
}

/// The document of the wire types of the miner protocol (Dokumentasi.md section 5.3).
#[must_use]
pub fn wire_schema() -> Value {
    let mut schemas = Schemas::new();
    schemas.add::<ParamSpec>("ParamSpec");
    schemas.add::<PgType>("PgType");
    schemas.add::<Ident>("Ident");
    schemas.add::<Opclass>("Opclass");
    schemas.add::<IndexColumn>("IndexColumn");
    schemas.add::<IndexMethod>("IndexMethod");
    schemas.add::<SortOrder>("SortOrder");
    schemas.add::<NullsOrder>("NullsOrder");
    schemas.add::<IndexSpec>("IndexSpec");
    schemas.add::<Solution>("Solution");
    schemas.add::<Limits>("Limits");
    schemas.add::<ResultOrder>("ResultOrder");
    schemas.add::<SchemaVersion>("SchemaVersion");
    schemas.add::<OptimizeRequest>("OptimizeRequest");
    schemas.add::<OptimizeResponse>("OptimizeResponse");
    schemas.add::<ErrorCode>("ErrorCode");
    schemas.add::<ErrorEnvelope>("ErrorEnvelope");
    schemas.finish(
        "tera wire types",
        "The wire types of the miner protocol (Dokumentasi.md section 5.3).",
        WIRE_SCHEMA_ID,
    )
}

/// The files the generator writes, relative to the root of the repository.
fn documents() -> Vec<(&'static str, Value)> {
    vec![(WIRE_SCHEMA_PATH, wire_schema())]
}

/// The text of one document, as it is written to the file.
fn render(document: &Value) -> String {
    let mut text = serde_json::to_string_pretty(document).expect("the document is serialisable");
    text.push('\n');
    text
}

/// Write one document to its file.
fn write_document(root: &Path, relative: &str, text: &str) -> Result<(), Failure> {
    let path = root.join(relative);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            Failure::check(format!(
                "gen-schema: cannot create {}: {e}",
                parent.display()
            ))
        })?;
    }
    std::fs::write(&path, text)
        .map_err(|e| Failure::check(format!("gen-schema: cannot write {}: {e}", path.display())))
}

/// Run the check: write the schemas, or compare them with the committed ones.
pub fn run(args: &[String]) -> Result<(), Failure> {
    let mut check = false;
    for arg in args {
        match arg.as_str() {
            "--check" => check = true,
            other => return Err(Failure::usage(format!("unknown option: {other}"))),
        }
    }
    let root = crate::repo_root();
    let mut problems: Vec<String> = Vec::new();
    for (relative, document) in documents() {
        let text = render(&document);
        let path = root.join(relative);
        if check {
            match std::fs::read_to_string(&path) {
                Ok(current) if current == text => {}
                Ok(_) => problems.push(format!("{relative} is out of date")),
                Err(_) => problems.push(format!("{relative} is missing")),
            }
        } else {
            write_document(&root, relative, &text)?;
            println!("gen-schema: wrote {relative}");
        }
    }
    if !check {
        return Ok(());
    }
    if problems.is_empty() {
        println!("gen-schema: the committed schemas are up to date");
        return Ok(());
    }
    Err(Failure::check(format!(
        "gen-schema: the committed schemas are not up to date:\n  {}\nrun `cargo xtask gen-schema` and commit the result",
        problems.join("\n  ")
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_document_holds_every_root_type() {
        let document = wire_schema();
        let properties = document["properties"].as_object().expect("properties");
        for name in [
            "ParamSpec",
            "IndexColumn",
            "IndexSpec",
            "Solution",
            "Limits",
            "OptimizeRequest",
            "OptimizeResponse",
            "ErrorEnvelope",
        ] {
            assert!(properties.contains_key(name), "{name} is a root type");
        }
        let definitions = document["$defs"].as_object().expect("definitions");
        assert!(definitions.contains_key("OptimizeRequest"));
        assert!(definitions.contains_key("ErrorCode"));
    }

    #[test]
    fn the_document_is_valid_json_and_stable() {
        let document = wire_schema();
        let text = render(&document);
        let parsed: Value = serde_json::from_str(&text).expect("json");
        assert_eq!(parsed, document);
        assert_eq!(render(&parsed), text);
    }
}
