//! Plugin SDK: shared wire encoding plus the export macro that turns a
//! flow-core NodePlugin into a C ABI entry point.
//!
//! A plugin cdylib crate is three lines:
//!
//! ```ignore
//! nodeflow_plugin_sdk::export_plugin!(nodes_values::ValuesPlugin);
//! ```

pub mod capability;
pub mod wire;

pub use capability::{CallCapabilityVtable, CapabilityClient, CAPABILITY_ENTRY_SYMBOL};
pub use nodeflow_plugin_abi as abi;
pub use nodeflow_plugin_abi::{status, HostApi, PluginApi, ABI_VERSION};

// Re-exported so the export macro expands without the plugin crate having to
// depend on these directly.
pub use flow_core;
pub use serde_json;

use flow_core::{NodePlugin, NodeRegistry, PluginRegistry};

/// Capabilities a plugin can use, from its manifest.
pub fn required_capabilities(plugin: &impl NodePlugin) -> Vec<String> {
    plugin.manifest().requires
}

/// Build the node registry for a single plugin.
pub fn build_registry(plugin: impl NodePlugin + 'static) -> Result<NodeRegistry, String> {
    let mut plugins = PluginRegistry::new();
    plugins.register_plugin(plugin).map_err(|e| e.to_string())?;
    plugins.build_node_registry().map_err(|e| e.to_string())
}

/// Describe a plugin as { manifest, nodes, cacheable } JSON for the host.
pub fn catalog_document(plugin: impl NodePlugin + 'static) -> Result<String, String> {
    let mut plugins = PluginRegistry::new();
    plugins.register_plugin(plugin).map_err(|e| e.to_string())?;
    let (manifests, registry) = plugins.build().map_err(|e| e.to_string())?;
    let manifest = manifests
        .into_iter()
        .next()
        .ok_or("plugin produced no manifest")?;
    let nodes = registry.definitions();
    let mut cacheable = Vec::new();
    for definition in &nodes {
        if registry
            .processor(&definition.kind)
            .map(|processor| processor.cacheable())
            .unwrap_or(false)
        {
            cacheable.push(definition.kind.clone());
        }
    }
    serde_json::to_string(&serde_json::json!({
        "manifest": manifest,
        "nodes": nodes,
        "cacheable": cacheable,
    }))
    .map_err(|e| e.to_string())
}

/// Decode the request frame, run the node and encode the response frame.
pub fn invoke(
    registry: &NodeRegistry,
    kind: &str,
    params: &serde_json::Value,
    request: &[u8],
) -> Result<Vec<u8>, String> {
    let inputs = wire::decode_map(request)?;
    let processor = registry.processor(kind).map_err(|e| e.to_string())?;
    let outputs = processor.process(&inputs, params)?;
    wire::encode_map(&outputs)
}

/// Build the C ABI entry point for a NodePlugin. The plugin cdylib must use
/// crate-type = ["cdylib"] so that the entry symbol is not linked into the
/// static host build (several domains would collide).
#[macro_export]
macro_rules! export_plugin {
    ($plugin:expr) => {
        #[doc(hidden)]
        mod __nodeflow_plugin_export {
            use std::ffi::{c_char, CStr, CString};
            use std::sync::OnceLock;

            use $crate::abi::{status, HostApi, PluginApi, ABI_VERSION};
            use $crate::flow_core::NodeRegistry;

            static REGISTRY: OnceLock<NodeRegistry> = OnceLock::new();
            static API: PluginApi = PluginApi {
                abi_version: ABI_VERSION,
                size: std::mem::size_of::<PluginApi>(),
                init: Some(init),
                catalog_json: Some(catalog_json),
                process: Some(process),
                free_string: Some(free_string),
                free_buffer: Some(free_buffer),
                shutdown: None,
            };

            fn registry() -> &'static NodeRegistry {
                REGISTRY.get_or_init(|| {
                    $crate::build_registry($plugin).expect("plugin registry must build")
                })
            }

            extern "C" fn init(host: *const HostApi) -> i32 {
                let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    // SAFETY: the host passes a live ABI table. Validate its
                    // prefix before accessing capability negotiation fields.
                    let Ok(api) = (unsafe { HostApi::from_raw(host) }) else {
                        return status::UNSUPPORTED;
                    };
                    for name in $crate::required_capabilities(&$plugin) {
                        let _ = $crate::capability::install_from_host(api, &name);
                    }
                    let _ = registry();
                    status::OK
                }));
                outcome.unwrap_or(status::PANIC)
            }

            extern "C" fn catalog_json() -> *mut c_char {
                let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    $crate::catalog_document($plugin)
                        .and_then(|json| CString::new(json).map_err(|e| e.to_string()))
                }));
                match outcome {
                    Ok(Ok(value)) => value.into_raw(),
                    _ => std::ptr::null_mut(),
                }
            }

            /// Hand a byte buffer to the host; ownership transfers to the
            /// caller, which must release it with free_buffer.
            unsafe fn write_response(
                bytes: Vec<u8>,
                response: *mut *mut u8,
                response_len: *mut usize,
            ) {
                if response.is_null() || response_len.is_null() {
                    return;
                }
                let mut boxed = bytes.into_boxed_slice();
                let len = boxed.len();
                let ptr = if len == 0 {
                    std::ptr::null_mut()
                } else {
                    boxed.as_mut_ptr()
                };
                if len > 0 {
                    std::mem::forget(boxed);
                }
                unsafe {
                    *response = ptr;
                    *response_len = len;
                }
            }

            extern "C" fn process(
                kind: *const c_char,
                params_json: *const c_char,
                request: *const u8,
                request_len: usize,
                response: *mut *mut u8,
                response_len: *mut usize,
            ) -> i32 {
                let status_result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        if kind.is_null() {
                            return Err("plugin process called with null kind".to_string());
                        }
                        if params_json.is_null() {
                            return Err("plugin process called with null params_json".to_string());
                        }
                        let kind = unsafe { CStr::from_ptr(kind) }
                            .to_string_lossy()
                            .into_owned();
                        let params_text = unsafe { CStr::from_ptr(params_json) }
                            .to_string_lossy()
                            .into_owned();
                        let params = if params_text.trim().is_empty() {
                            $crate::serde_json::json!({})
                        } else {
                            $crate::serde_json::from_str(&params_text)
                                .map_err(|e| format!("invalid params JSON: {e}"))?
                        };
                        let request = if request.is_null() || request_len == 0 {
                            &[][..]
                        } else {
                            unsafe { std::slice::from_raw_parts(request, request_len) }
                        };
                        $crate::invoke(registry(), &kind, &params, request)
                    }));
                    match outcome {
                        Ok(Ok(bytes)) => {
                            unsafe { write_response(bytes, response, response_len) };
                            status::OK
                        }
                        Ok(Err(message)) => {
                            unsafe { write_response(message.into_bytes(), response, response_len) };
                            status::ERROR
                        }
                        Err(payload) => {
                            let message = payload
                                .downcast_ref::<&str>()
                                .map(|text| (*text).to_string())
                                .or_else(|| payload.downcast_ref::<String>().cloned())
                                .unwrap_or_else(|| "plugin panicked".to_string());
                            unsafe { write_response(message.into_bytes(), response, response_len) };
                            status::PANIC
                        }
                    }
                }));
                status_result.unwrap_or(status::PANIC)
            }

            extern "C" fn free_string(value: *mut c_char) {
                if !value.is_null() {
                    unsafe { drop(CString::from_raw(value)) };
                }
            }

            extern "C" fn free_buffer(ptr: *mut u8, len: usize) {
                if !ptr.is_null() && len > 0 {
                    unsafe {
                        drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)));
                    }
                }
            }

            #[no_mangle]
            pub extern "C" fn nodeflow_plugin_entry() -> *const PluginApi {
                &API
            }
        }
    };
}

/// Define the C ABI capability table and `pub fn capability() -> &'static Capability`
/// for a capability backend crate, sharing strict null checks, JSON validation,
/// and panic-payload capture across all capability backends.
#[macro_export]
macro_rules! define_capability {
    ($name:literal, $call_op:path) => {
        unsafe fn __nodeflow_cap_write_response(
            bytes: Vec<u8>,
            response: *mut *mut u8,
            response_len: *mut usize,
        ) {
            if response.is_null() || response_len.is_null() {
                return;
            }
            let mut boxed = bytes.into_boxed_slice();
            let len = boxed.len();
            let ptr = if len == 0 {
                std::ptr::null_mut()
            } else {
                boxed.as_mut_ptr()
            };
            if len > 0 {
                std::mem::forget(boxed);
            }
            unsafe {
                *response = ptr;
                *response_len = len;
            }
        }

        extern "C" fn __nodeflow_cap_call(
            op: *const std::ffi::c_char,
            params_json: *const std::ffi::c_char,
            request: *const u8,
            request_len: usize,
            response: *mut *mut u8,
            response_len: *mut usize,
        ) -> i32 {
            let status_result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    if op.is_null() {
                        return Err(concat!($name, " capability called with null op").to_string());
                    }
                    if params_json.is_null() {
                        return Err(
                            concat!($name, " capability called with null params_json").to_string()
                        );
                    }
                    let op = unsafe { std::ffi::CStr::from_ptr(op) }
                        .to_string_lossy()
                        .into_owned();
                    let params_text = unsafe { std::ffi::CStr::from_ptr(params_json) }
                        .to_string_lossy()
                        .into_owned();
                    let params = if params_text.trim().is_empty() {
                        $crate::serde_json::json!({})
                    } else {
                        $crate::serde_json::from_str(&params_text)
                            .map_err(|e| format!("invalid params JSON: {e}"))?
                    };
                    let request = if request.is_null() || request_len == 0 {
                        &[][..]
                    } else {
                        unsafe { std::slice::from_raw_parts(request, request_len) }
                    };
                    let inputs = $crate::wire::decode_map(request)?;
                    $call_op(&op, &params, &inputs)
                        .and_then(|outputs| $crate::wire::encode_map(&outputs))
                }));
                match outcome {
                    Ok(Ok(bytes)) => {
                        unsafe { __nodeflow_cap_write_response(bytes, response, response_len) };
                        $crate::abi::status::OK
                    }
                    Ok(Err(message)) => {
                        unsafe {
                            __nodeflow_cap_write_response(
                                message.into_bytes(),
                                response,
                                response_len,
                            )
                        };
                        $crate::abi::status::ERROR
                    }
                    Err(payload) => {
                        let message = payload
                            .downcast_ref::<&str>()
                            .map(|text| (*text).to_string())
                            .or_else(|| payload.downcast_ref::<String>().cloned())
                            .unwrap_or_else(|| concat!($name, " capability panicked").to_string());
                        unsafe {
                            __nodeflow_cap_write_response(
                                message.into_bytes(),
                                response,
                                response_len,
                            )
                        };
                        $crate::abi::status::PANIC
                    }
                }
            }));
            status_result.unwrap_or($crate::abi::status::PANIC)
        }

        extern "C" fn __nodeflow_cap_free_buffer(ptr: *mut u8, len: usize) {
            if !ptr.is_null() && len > 0 {
                unsafe {
                    drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)));
                }
            }
        }

        static __NODEFLOW_CAP_VTABLE: $crate::CallCapabilityVtable = $crate::CallCapabilityVtable {
            abi_version: $crate::ABI_VERSION,
            size: std::mem::size_of::<$crate::CallCapabilityVtable>(),
            call: Some(__nodeflow_cap_call as $crate::capability::CallFn),
            free_buffer: Some(__nodeflow_cap_free_buffer),
        };

        static __NODEFLOW_CAP_NAME: &[u8] = concat!($name, "\0").as_bytes();

        struct __NodeflowSyncCapability($crate::abi::Capability);
        unsafe impl Send for __NodeflowSyncCapability {}
        unsafe impl Sync for __NodeflowSyncCapability {}

        static __NODEFLOW_CAPABILITY: __NodeflowSyncCapability =
            __NodeflowSyncCapability($crate::abi::Capability {
                name: __NODEFLOW_CAP_NAME.as_ptr() as *const std::ffi::c_char,
                version: $crate::ABI_VERSION,
                size: std::mem::size_of::<$crate::abi::Capability>(),
                vtable: &__NODEFLOW_CAP_VTABLE as *const $crate::CallCapabilityVtable
                    as *const std::ffi::c_void,
            });

        /// The static description the host installs into its capability table.
        pub fn capability() -> &'static $crate::abi::Capability {
            &__NODEFLOW_CAPABILITY.0
        }
    };
}
