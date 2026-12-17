//! A panicking node must be reported as a status, never as an unwind across
//! the C ABI boundary.

use std::ffi::{c_char, CString};
use std::sync::Arc;

use flow_core::{
    InputMap, NodeDefinition, NodePlugin, NodePluginManifest, NodeRegistry, OutputMap, Processor,
};
use nodeflow_plugin_sdk::abi::status;

struct Panicky;

impl Processor for Panicky {
    fn process(
        &self,
        _inputs: &InputMap,
        _params: &serde_json::Value,
    ) -> Result<OutputMap, String> {
        panic!("boom from the plugin");
    }
}

struct Failing;

impl Processor for Failing {
    fn process(
        &self,
        _inputs: &InputMap,
        _params: &serde_json::Value,
    ) -> Result<OutputMap, String> {
        Err("deliberate failure".to_string())
    }
}

struct TestPlugin;

impl NodePlugin for TestPlugin {
    fn manifest(&self) -> NodePluginManifest {
        NodePluginManifest::new("test.panic", "0.0.0", "Panic Test", ["test"]).with_domain("test")
    }

    fn register(&self, registry: &mut NodeRegistry) -> flow_core::Result<()> {
        for (kind, processor) in [
            (
                "test.panic.explode",
                Arc::new(Panicky) as Arc<dyn Processor>,
            ),
            ("test.panic.fail", Arc::new(Failing) as Arc<dyn Processor>),
        ] {
            registry.register(
                NodeDefinition {
                    kind: kind.to_string(),
                    label: kind.to_string(),
                    category: "Test".to_string(),
                    description: "test node".to_string(),
                    inputs: vec![],
                    outputs: vec![],
                    params_schema: serde_json::json!({ "type": "object", "properties": {} }),
                },
                processor,
            )?;
        }
        Ok(())
    }
}

nodeflow_plugin_sdk::export_plugin!(crate::TestPlugin);

fn call(
    process: extern "C" fn(
        *const c_char,
        *const c_char,
        *const u8,
        usize,
        *mut *mut u8,
        *mut usize,
    ) -> i32,
    kind: &str,
) -> (i32, String) {
    let entry = crate::__nodeflow_plugin_export::nodeflow_plugin_entry();
    let api = unsafe { &*entry };
    let kind = CString::new(kind).unwrap();
    let params = CString::new("{}").unwrap();
    let request: [u8; 0] = [];
    let mut response: *mut u8 = std::ptr::null_mut();
    let mut response_len: usize = 0;
    let status = process(
        kind.as_ptr(),
        params.as_ptr(),
        request.as_ptr(),
        0,
        &mut response,
        &mut response_len,
    );
    let message = if response.is_null() || response_len == 0 {
        String::new()
    } else {
        // The response is length-delimited raw bytes, not a C string.
        String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(response, response_len) })
            .into_owned()
    };
    if !response.is_null() && response_len > 0 {
        (api.free_buffer.unwrap())(response, response_len);
    }
    (status, message)
}

#[test]
fn panics_become_status_values() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));

    let api = unsafe { &*crate::__nodeflow_plugin_export::nodeflow_plugin_entry() };
    let process = api.process.expect("process is exported");

    let (code, message) = call(process, "test.panic.explode");
    std::panic::set_hook(previous);
    assert_eq!(code, status::PANIC, "message: {message}");
    assert!(message.contains("boom"), "unexpected message: {message}");

    let (code, message) = call(process, "test.panic.fail");
    assert_eq!(code, status::ERROR);
    assert_eq!(message, "deliberate failure");

    let (code, message) = call(process, "test.panic.missing");
    assert_eq!(code, status::ERROR);
    assert!(
        message.contains("test.panic.missing"),
        "unexpected message: {message}"
    );
}

#[test]
fn the_entry_point_is_described_by_the_abi() {
    let api = unsafe { &*crate::__nodeflow_plugin_export::nodeflow_plugin_entry() };
    assert_eq!(
        api.abi_version >> 16,
        nodeflow_plugin_abi::ABI_VERSION >> 16
    );
    assert!(api.catalog_json.is_some());
    assert!(api.free_buffer.is_some());
}

#[test]
fn null_pointers_and_bad_params_json_return_error_without_ub() {
    let api = unsafe { &*crate::__nodeflow_plugin_export::nodeflow_plugin_entry() };
    let process = api.process.expect("process is exported");
    let free_buffer = api.free_buffer.expect("free_buffer is exported");

    let params = CString::new("{}").unwrap();
    let mut response: *mut u8 = std::ptr::null_mut();
    let mut response_len: usize = 0;

    // Null kind pointer
    let code = process(
        std::ptr::null(),
        params.as_ptr(),
        std::ptr::null(),
        0,
        &mut response,
        &mut response_len,
    );
    assert_eq!(code, status::ERROR);
    if !response.is_null() && response_len > 0 {
        free_buffer(response, response_len);
    }

    // Malformed params_json
    let kind = CString::new("test.panic.fail").unwrap();
    let bad_params = CString::new("{not valid json").unwrap();
    response = std::ptr::null_mut();
    response_len = 0;
    let code = process(
        kind.as_ptr(),
        bad_params.as_ptr(),
        std::ptr::null(),
        0,
        &mut response,
        &mut response_len,
    );
    assert_eq!(code, status::ERROR);
    let msg =
        String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(response, response_len) })
            .into_owned();
    free_buffer(response, response_len);
    assert!(msg.contains("invalid params JSON"), "unexpected msg: {msg}");

    // Null response out-pointers should not crash
    let code = process(
        std::ptr::null(),
        std::ptr::null(),
        std::ptr::null(),
        0,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
    );
    assert_eq!(code, status::ERROR);
}

mod test_cap {
    use nodeflow_plugin_sdk::wire::ValueMap;

    fn call_op(
        op: &str,
        _params: &serde_json::Value,
        _inputs: &ValueMap,
    ) -> Result<ValueMap, String> {
        match op {
            "panic" => panic!("cap boom"),
            "ok" => Ok(ValueMap::new()),
            other => Err(format!("unknown op {other}")),
        }
    }

    nodeflow_plugin_sdk::define_capability!("testcap", call_op);
}

#[test]
fn define_capability_handles_ok_err_panic_and_nulls() {
    let cap = test_cap::capability();
    let client = unsafe { nodeflow_plugin_sdk::CapabilityClient::from_raw(cap) }.unwrap();
    assert!(client
        .invoke("ok", &serde_json::json!({}), &Default::default())
        .is_ok());
    let err = client
        .invoke("nope", &serde_json::json!({}), &Default::default())
        .unwrap_err();
    assert!(err.contains("unknown op nope"));

    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let panic_err = client
        .invoke("panic", &serde_json::json!({}), &Default::default())
        .unwrap_err();
    std::panic::set_hook(previous);
    assert!(panic_err.contains("cap boom"), "unexpected: {panic_err}");
}
