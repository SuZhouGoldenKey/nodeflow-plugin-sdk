//! Dynamic fixture used to prove release DLL panics do not abort the host.
use flow_core::{
    InputMap, NodeDefinition, NodePlugin, NodePluginManifest, NodeRegistry, OutputMap, Processor,
};
use std::sync::Arc;

struct Panicky;
impl Processor for Panicky {
    fn process(&self, _: &InputMap, _: &serde_json::Value) -> Result<OutputMap, String> {
        panic!("release panic isolation fixture");
    }
}
struct PanicPlugin;
impl NodePlugin for PanicPlugin {
    fn manifest(&self) -> NodePluginManifest {
        NodePluginManifest::new("test.panic", "0.0.0", "Panic fixture", ["test"])
            .with_domain("test")
    }
    fn register(&self, registry: &mut NodeRegistry) -> flow_core::Result<()> {
        registry.register(
            NodeDefinition {
                kind: "test.panic.explode".into(),
                label: "Panic".into(),
                category: "Test".into(),
                description: "Release panic fixture".into(),
                inputs: vec![],
                outputs: vec![],
                params_schema: serde_json::json!({"type": "object", "properties": {}}),
            },
            Arc::new(Panicky),
        )
    }
}
nodeflow_plugin_sdk::export_plugin!(crate::PanicPlugin);
