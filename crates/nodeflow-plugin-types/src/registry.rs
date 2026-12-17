use std::collections::HashMap;
use std::sync::Arc;

use crate::error::{FlowError, Result};
use crate::node::NodeDefinition;
use crate::value::Value;

pub type InputMap = HashMap<String, Value>;
pub type OutputMap = HashMap<String, Value>;

/// A node implementation. Processors must be thread-safe because the engine
/// executes independent branches in parallel.
pub trait Processor: Send + Sync {
    fn process(
        &self,
        inputs: &InputMap,
        params: &serde_json::Value,
    ) -> std::result::Result<OutputMap, String>;

    /// Whether the engine may memoize this processor's output. Defaults to
    /// `false` so a processor with side effects is never cached by accident.
    fn cacheable(&self) -> bool {
        false
    }
}

struct RegisteredNode {
    definition: NodeDefinition,
    processor: Arc<dyn Processor>,
}

/// Collection of all node kinds known to the application.
#[derive(Default)]
pub struct NodeRegistry {
    nodes: HashMap<String, Arc<RegisteredNode>>,
}

impl NodeRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(
        &mut self,
        definition: NodeDefinition,
        processor: Arc<dyn Processor>,
    ) -> Result<()> {
        if self.nodes.contains_key(&definition.kind) {
            return Err(FlowError::Validation(format!(
                "duplicate node kind: {}",
                definition.kind
            )));
        }
        self.nodes.insert(
            definition.kind.clone(),
            Arc::new(RegisteredNode {
                definition,
                processor,
            }),
        );
        Ok(())
    }

    pub fn definition(&self, kind: &str) -> Result<&NodeDefinition> {
        self.nodes
            .get(kind)
            .map(|n| &n.definition)
            .ok_or_else(|| FlowError::UnknownNodeKind(kind.to_string()))
    }

    pub fn processor(&self, kind: &str) -> Result<Arc<dyn Processor>> {
        self.nodes
            .get(kind)
            .map(|n| n.processor.clone())
            .ok_or_else(|| FlowError::UnknownNodeKind(kind.to_string()))
    }

    pub fn definitions(&self) -> Vec<NodeDefinition> {
        let mut defs: Vec<_> = self.nodes.values().map(|n| n.definition.clone()).collect();
        defs.sort_by(|a, b| {
            a.category
                .cmp(&b.category)
                .then_with(|| a.label.cmp(&b.label))
        });
        defs
    }

    pub fn kinds(&self) -> Vec<String> {
        self.nodes.keys().cloned().collect()
    }
}
