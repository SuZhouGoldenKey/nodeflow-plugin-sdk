use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::{FlowError, NodeDefinition, NodeRegistry, Result};

/// Localized strings for a single node in a single locale.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NodeLocaleEntry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    /// Per-node parameter title overrides (param_key -> localized title).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, String>,
    /// Per-node enum option labels (param_key -> { option_value -> localized label }).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub options: BTreeMap<String, BTreeMap<String, String>>,
}

/// Plugin-owned localization bundle embedded in `NodePluginManifest`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PluginI18n {
    /// Deployment domain display names (locale -> label).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub domain: BTreeMap<String, String>,
    /// Palette subgroup display names (group_key -> { locale -> label }).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub groups: BTreeMap<String, BTreeMap<String, String>>,
    /// Per-node translations (node_kind -> { locale -> NodeLocaleEntry }).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub nodes: BTreeMap<String, BTreeMap<String, NodeLocaleEntry>>,
    /// Plugin-wide shared parameter titles (param_key -> { locale -> title }).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, BTreeMap<String, String>>,
}

/// Self-description of a compile-time node package.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NodePluginManifest {
    pub id: String,
    pub version: String,
    /// Previous versions whose saved workflows this release can execute.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub compatible_workflow_versions: Vec<String>,
    pub display_name: String,
    pub capabilities: Vec<String>,
    /// Deployment domain, e.g. \"image\". Mirrors the first segment of every
    /// node kind so the UI can group the palette by domain.
    #[serde(default)]
    pub domain: String,
    /// Node kinds contributed by this plugin. The plugin registry fills this
    /// in while it builds the node registry, so a plugin never has to list its
    /// own kinds twice.
    #[serde(default)]
    pub nodes: Vec<String>,
    /// Host capabilities this plugin needs, e.g. \"opencv\". Reserved for the
    /// dynamic plugin ABI: a host without the capability must not register the
    /// nodes that depend on it.
    #[serde(default)]
    pub requires: Vec<String>,
    /// Optional plugin-owned localization bundle (zero-break addition to ABI v1 JSON catalog).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub i18n: Option<PluginI18n>,
}

impl NodePluginManifest {
    pub fn new(
        id: impl Into<String>,
        version: impl Into<String>,
        display_name: impl Into<String>,
        capabilities: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        Self {
            id: id.into(),
            version: version.into(),
            compatible_workflow_versions: Vec::new(),
            display_name: display_name.into(),
            capabilities: capabilities.into_iter().map(Into::into).collect(),
            domain: String::new(),
            nodes: Vec::new(),
            requires: Vec::new(),
            i18n: None,
        }
    }

    pub fn compatible_with_workflows_from(mut self, version: impl Into<String>) -> Self {
        self.compatible_workflow_versions.push(version.into());
        self
    }

    pub fn supports_workflow_version(&self, version: &str) -> bool {
        self.version == version
            || self
                .compatible_workflow_versions
                .iter()
                .any(|previous| previous == version)
    }

    /// Set the deployment domain shown by the UI (builder style).
    pub fn with_domain(mut self, domain: impl Into<String>) -> Self {
        self.domain = domain.into();
        self
    }

    /// Declare a host capability the plugin needs (builder style).
    pub fn requiring(mut self, capability: impl Into<String>) -> Self {
        self.requires.push(capability.into());
        self
    }

    /// Attach a plugin-owned localization bundle parsed from an embedded JSON string.
    pub fn with_i18n_json(mut self, json: &str) -> Self {
        let parsed: PluginI18n =
            serde_json::from_str(json).expect("embedded plugin i18n.json must be valid PluginI18n");
        self.i18n = Some(parsed);
        self
    }
}

pub trait NodePlugin: Send + Sync {
    fn manifest(&self) -> NodePluginManifest;
    fn register(&self, registry: &mut NodeRegistry) -> Result<()>;
}

#[derive(Default)]
pub struct PluginRegistry {
    plugins: Vec<Box<dyn NodePlugin>>,
    ids: HashSet<String>,
}

impl PluginRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_plugin(&mut self, plugin: impl NodePlugin + 'static) -> Result<()> {
        let id = plugin.manifest().id;
        if !self.ids.insert(id.clone()) {
            return Err(FlowError::Validation(format!("duplicate plugin id: {id}")));
        }
        self.plugins.push(Box::new(plugin));
        Ok(())
    }

    /// Register every plugin and attribute the contributed node kinds to the
    /// plugin that registered them.
    pub fn build(&self) -> Result<(Vec<NodePluginManifest>, NodeRegistry)> {
        let mut nodes = NodeRegistry::new();
        let mut manifests = Vec::with_capacity(self.plugins.len());
        for plugin in &self.plugins {
            let mut manifest = plugin.manifest();
            let before: HashSet<String> = nodes.kinds().into_iter().collect();
            plugin.register(&mut nodes)?;
            let mut contributed: Vec<String> = nodes
                .kinds()
                .into_iter()
                .filter(|kind| !before.contains(kind))
                .collect();
            contributed.sort();
            manifest.nodes = contributed;
            manifests.push(manifest);
        }
        Ok((manifests, nodes))
    }

    pub fn build_node_registry(&self) -> Result<NodeRegistry> {
        Ok(self.build()?.1)
    }

    pub fn manifests(&self) -> Result<Vec<NodePluginManifest>> {
        Ok(self.build()?.0)
    }

    /// Manifests plus every node definition, ready to send to a UI.
    pub fn catalog(&self) -> Result<(Vec<NodePluginManifest>, Vec<NodeDefinition>)> {
        let (manifests, nodes) = self.build()?;
        Ok((manifests, nodes.definitions()))
    }
}
