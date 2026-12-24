//! What each visual type can be set to: the UI's registry, as `crates/agent` has it
//! (`catalog.json`, which a UI test keeps equal to the registry).
use serde::Deserialize;
use serde_json::Value;
use std::sync::OnceLock;

#[derive(Deserialize)]
pub struct Catalog {
    pub visuals: Vec<VisualDef>,
    pub themes: Vec<Value>,
}

#[derive(Deserialize)]
pub struct VisualDef {
    #[serde(rename = "type")]
    pub ty: String,
    pub label: String,
    pub roles: Vec<RoleDef>,
    pub objects: Vec<ObjectDef>,
}

#[derive(Deserialize)]
pub struct RoleDef {
    pub name: String,
    pub label: String,
    /// `grouping`, `value` or `any`.
    pub kind: String,
}

#[derive(Deserialize)]
pub struct ObjectDef {
    pub name: String,
    pub props: Vec<PropDef>,
}

#[derive(Deserialize)]
pub struct PropDef {
    pub name: String,
    #[serde(rename = "type")]
    pub ty: String,
    pub default: Value,
    pub min: Option<f64>,
    pub max: Option<f64>,
    #[serde(default)]
    pub options: Vec<String>,
}

pub fn catalog() -> &'static Catalog {
    static C: OnceLock<Catalog> = OnceLock::new();
    C.get_or_init(|| {
        serde_json::from_str(include_str!("../../agent/src/catalog.json"))
            .expect("catalog.json is valid")
    })
}

pub fn visual(ty: &str) -> Option<&'static VisualDef> {
    catalog().visuals.iter().find(|v| v.ty == ty)
}

impl VisualDef {
    pub fn prop(&self, object: &str, name: &str) -> Option<&'static PropDef>
    where
        Self: 'static,
    {
        let def = visual(&self.ty)?;
        let o = def.objects.iter().find(|o| o.name == object)?;
        o.props.iter().find(|p| p.name == name)
    }
}
