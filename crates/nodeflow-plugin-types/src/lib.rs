//! Plugin-side types only. Graph execution, scheduling and policy stay in the host.

pub mod error;
pub mod node;
pub mod plugin;
pub mod registry;
pub mod value;

pub use error::{FlowError, Result};
pub use node::NodeDefinition;
pub use plugin::{NodeLocaleEntry, NodePlugin, NodePluginManifest, PluginI18n, PluginRegistry};
pub use registry::{InputMap, NodeRegistry, OutputMap, Processor};
pub use value::{
    Color, CoordinateFrame, ImageData, Point, PortDirection, PortSpec, PortType, Rect,
    TemplateMatch, Value,
};
