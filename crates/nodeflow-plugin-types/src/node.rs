use serde::{Deserialize, Serialize};

use crate::value::PortSpec;

/// Static description of a node kind. This is what the UI palette renders.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct NodeDefinition {
    /// Stable unique identifier, e.g. "transform.rotate".
    pub kind: String,
    /// Human readable label, e.g. "Rotate".
    pub label: String,
    /// Palette grouping, e.g. "Transform".
    pub category: String,
    pub description: String,
    pub inputs: Vec<PortSpec>,
    pub outputs: Vec<PortSpec>,
    /// JSON Schema describing the editable params object.
    pub params_schema: serde_json::Value,
}

impl NodeDefinition {
    pub fn input(&self, name: &str) -> Option<&PortSpec> {
        self.inputs.iter().find(|p| p.name == name)
    }

    pub fn output(&self, name: &str) -> Option<&PortSpec> {
        self.outputs.iter().find(|p| p.name == name)
    }
}
