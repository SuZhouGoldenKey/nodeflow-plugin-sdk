use std::sync::Arc;

use nodeflow_plugin_sdk::flow_core::{
    InputMap, NodeDefinition, NodePlugin, NodePluginManifest, NodeRegistry, OutputMap, PortSpec,
    PortType, Processor, Value,
};
use nodeflow_plugin_sdk::serde_json::{self, json};

struct DoublePlugin;
struct Double;

impl Processor for Double {
    fn process(&self, inputs: &InputMap, _params: &serde_json::Value) -> Result<OutputMap, String> {
        let Some(Value::Number(value)) = inputs.get("input") else {
            return Err("expected a numeric input".into());
        };
        let doubled = value * 2.0;
        if !doubled.is_finite() {
            return Err("the result is not finite".into());
        }
        Ok(OutputMap::from([("output".into(), Value::Number(doubled))]))
    }

    fn cacheable(&self) -> bool {
        true
    }
}

impl NodePlugin for DoublePlugin {
    fn manifest(&self) -> NodePluginManifest {
        NodePluginManifest::new(
            "example.number",
            env!("CARGO_PKG_VERSION"),
            "Number example",
            ["example"],
        )
        .with_domain("example")
    }

    fn register(&self, registry: &mut NodeRegistry) -> nodeflow_plugin_sdk::flow_core::Result<()> {
        registry.register(
            NodeDefinition {
                kind: "example.number.double".into(),
                label: "Double a number".into(),
                category: "Example".into(),
                description: "Multiply a finite number by two.".into(),
                inputs: vec![PortSpec::input("input", PortType::Number)],
                outputs: vec![PortSpec::output("output", PortType::Number)],
                params_schema: json!({ "type": "object", "properties": {} }),
            },
            Arc::new(Double),
        )
    }
}

nodeflow_plugin_sdk::export_plugin!(crate::DoublePlugin);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doubles_a_number_and_rejects_bad_input() {
        let params = json!({});
        let input = |v| InputMap::from([("input".into(), v)]);
        assert_eq!(
            Double
                .process(&input(Value::Number(21.0)), &params)
                .unwrap()["output"],
            Value::Number(42.0)
        );
        assert!(Double.process(&input(Value::Bool(true)), &params).is_err());
        assert!(Double
            .process(&input(Value::Number(f64::MAX)), &params)
            .is_err());
    }
}
