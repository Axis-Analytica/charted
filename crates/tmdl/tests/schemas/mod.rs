//! Checks a report's files against Microsoft's schemas for them (vendored in
//! `schema/pbir`).
use std::path::Path;

const BASE: &str = "https://developer.microsoft.com/json-schemas/fabric/item/report/definition/";

struct Local(std::path::PathBuf);

impl jsonschema::Retrieve for Local {
    fn retrieve(
        &self,
        uri: &jsonschema::Uri<String>,
    ) -> Result<serde_json::Value, Box<dyn std::error::Error + Send + Sync>> {
        let rel = uri
            .as_str()
            .strip_prefix(BASE)
            .ok_or_else(|| format!("unexpected schema {uri}"))?;
        let rel = rel.replace("schema.embedded.json", "schema-embedded.json");
        Ok(serde_json::from_str(&load(&self.0.join(rel)))?)
    }
}

// The bookmark schema names a definition `DecomposedTree<…>`, which isn't a valid
// URI fragment for the validator.
fn load(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap().replace(
        "DecomposedTree<QueryExpressionContainer>",
        "DecomposedTree_QueryExpressionContainer",
    )
}

/// Validates each file in a report's `definition` folder against the schema it names
/// (references resolved here), and says how many there were.
pub fn validate<'a>(files: impl IntoIterator<Item = (&'a String, &'a String)>) -> usize {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("schema/pbir");
    let mut checked = 0;
    for (path, text) in files {
        let doc: serde_json::Value = serde_json::from_str(text).unwrap();
        let url = doc["$schema"]
            .as_str()
            .unwrap_or_else(|| panic!("{path} names no schema"));
        let rel = url.strip_prefix(BASE).unwrap();
        let schema: serde_json::Value = serde_json::from_str(&load(&root.join(rel))).unwrap();
        let v = jsonschema::options()
            .with_retriever(Local(root.clone()))
            .build(&schema)
            .unwrap_or_else(|e| panic!("{rel}: {e}"));
        let errors: Vec<String> = v
            .iter_errors(&doc)
            .map(|e| format!("{e} at {}", e.instance_path()))
            .collect();
        assert!(errors.is_empty(), "{path}:\n{}", errors.join("\n"));
        checked += 1;
    }
    checked
}
