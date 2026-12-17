//! Capability negotiation.
//!
//! A capability is a named, versioned endpoint that speaks exactly the same
//! protocol as a plugin: op name, params JSON and a framed request/response.
//! A plugin declares the capabilities it can use in its manifest, and the host
//! hands them over through HostApi.capability_get during init.

use std::ffi::{c_char, CString};
use std::sync::RwLock;

use flow_core::{ImageData, Value};
use nodeflow_plugin_abi::{Capability, ABI_VERSION};

use crate::wire;

/// Symbol a capability cdylib exports.
pub const CAPABILITY_ENTRY_SYMBOL: &str = "nodeflow_capability_entry";

pub type CallFn = extern "C" fn(
    op: *const c_char,
    params_json: *const c_char,
    request: *const u8,
    request_len: usize,
    response: *mut *mut u8,
    response_len: *mut usize,
) -> i32;

/// Prefix read before dereferencing the full [`CallCapabilityVtable`].
#[repr(C)]
struct VtableHeader {
    abi_version: u32,
    size: usize,
}

/// Prefix read before dereferencing the full [`Capability`].
#[repr(C)]
struct CapabilityHeader {
    name: *const c_char,
    version: u32,
    size: usize,
}

struct ForeignBufferGuard {
    ptr: *mut u8,
    len: usize,
    free_buffer: extern "C" fn(*mut u8, usize),
}

impl Drop for ForeignBufferGuard {
    fn drop(&mut self) {
        if !self.ptr.is_null() && self.len > 0 {
            (self.free_buffer)(self.ptr, self.len);
        }
    }
}

/// Layout behind Capability.vtable.
#[repr(C)]
pub struct CallCapabilityVtable {
    pub abi_version: u32,
    pub size: usize,
    pub call: Option<CallFn>,
    pub free_buffer: Option<extern "C" fn(*mut u8, usize)>,
}

#[derive(Clone, Copy)]
pub struct CapabilityClient {
    call: CallFn,
    free_buffer: extern "C" fn(*mut u8, usize),
}

impl CapabilityClient {
    /// Read a capability handed over by the host.
    ///
    /// # Safety
    ///
    /// The capability and the library owning it must stay alive for every
    /// call made through the returned client.
    pub unsafe fn from_raw(capability: *const Capability) -> Result<Self, String> {
        if capability.is_null() {
            return Err("capability is null".to_string());
        }
        if (capability as usize) % std::mem::align_of::<Capability>() != 0 {
            return Err("capability pointer is unaligned".to_string());
        }
        let cap_header = unsafe { &*capability.cast::<CapabilityHeader>() };
        if cap_header.size < std::mem::size_of::<Capability>() {
            return Err("capability descriptor is too small".to_string());
        }
        let capability = unsafe { &*capability };
        if capability.vtable.is_null() {
            return Err("capability has no vtable".to_string());
        }
        if (capability.vtable as usize) % std::mem::align_of::<CallCapabilityVtable>() != 0 {
            return Err("capability vtable pointer is unaligned".to_string());
        }
        let header = unsafe { &*capability.vtable.cast::<VtableHeader>() };
        if header.abi_version >> 16 != ABI_VERSION >> 16 {
            return Err(format!(
                "capability ABI {:#010x} is incompatible",
                header.abi_version
            ));
        }
        if header.size < std::mem::size_of::<CallCapabilityVtable>() {
            return Err("capability vtable is too small".to_string());
        }
        let vtable = unsafe { &*(capability.vtable as *const CallCapabilityVtable) };
        Ok(Self {
            call: vtable.call.ok_or("capability exports no call")?,
            free_buffer: vtable
                .free_buffer
                .ok_or("capability exports no free_buffer")?,
        })
    }

    pub fn invoke(
        &self,
        op: &str,
        params: &serde_json::Value,
        inputs: &wire::ValueMap,
    ) -> Result<wire::ValueMap, String> {
        let op = CString::new(op).map_err(|e| e.to_string())?;
        let params = CString::new(serde_json::to_vec(params).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        let request = wire::encode_map(inputs)?;

        let mut response: *mut u8 = std::ptr::null_mut();
        let mut response_len: usize = 0;
        let status = (self.call)(
            op.as_ptr(),
            params.as_ptr(),
            request.as_ptr(),
            request.len(),
            &mut response,
            &mut response_len,
        );
        let _guard = ForeignBufferGuard {
            ptr: response,
            len: response_len,
            free_buffer: self.free_buffer,
        };
        let bytes: &[u8] = if response.is_null() || response_len == 0 {
            &[]
        } else {
            unsafe { std::slice::from_raw_parts(response, response_len) }
        };
        if status == 0 {
            wire::decode_map(bytes)
        } else {
            Err(String::from_utf8_lossy(bytes).into_owned())
        }
    }
}

static INSTALLED: RwLock<Vec<(String, CapabilityClient)>> = RwLock::new(Vec::new());

const POISON_ERR: &str = "capability registry lock poisoned";

/// Install a capability client, returning an error if the registry lock is poisoned.
pub fn try_install(name: &str, client: CapabilityClient) -> Result<(), String> {
    let mut installed = INSTALLED.write().map_err(|_| POISON_ERR.to_string())?;
    if let Some(slot) = installed.iter_mut().find(|(key, _)| key == name) {
        slot.1 = client;
    } else {
        installed.push((name.to_string(), client));
    }
    Ok(())
}

pub fn install(name: &str, client: CapabilityClient) {
    let _ = try_install(name, client);
}

/// Look up an installed capability client, returning an error if the registry lock is poisoned.
pub fn try_client(name: &str) -> Result<Option<CapabilityClient>, String> {
    let installed = INSTALLED.read().map_err(|_| POISON_ERR.to_string())?;
    Ok(installed
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, client)| *client))
}

pub fn client(name: &str) -> Option<CapabilityClient> {
    try_client(name).ok().flatten()
}

pub fn is_installed(name: &str) -> bool {
    client(name).is_some()
}

/// Drop every installed capability, returning an error if the registry lock is poisoned.
pub fn try_clear() -> Result<(), String> {
    INSTALLED
        .write()
        .map_err(|_| POISON_ERR.to_string())?
        .clear();
    Ok(())
}

/// Drop every installed capability (used by tests and shutdown).
pub fn clear() {
    let _ = try_clear();
}

/// Invoke an operation on a named capability, surfacing both missing-capability
/// and poisoned-registry errors cleanly.
pub fn invoke_op(
    capability: &str,
    op: &str,
    params: &serde_json::Value,
    inputs: &wire::ValueMap,
) -> Result<wire::ValueMap, String> {
    let client = try_client(capability)?
        .ok_or_else(|| format!("the {capability} capability is not available"))?;
    client.invoke(op, params, inputs)
}

/// Extract a required string field from capability outputs.
pub fn take_string(
    outputs: &mut wire::ValueMap,
    capability: &str,
    key: &str,
) -> Result<String, String> {
    match outputs.remove(key) {
        Some(Value::String(s)) => Ok(s),
        _ => Err(format!("the {capability} capability returned no {key}")),
    }
}

/// Extract an optional string field from capability outputs.
pub fn take_opt_string(outputs: &mut wire::ValueMap, key: &str) -> Option<String> {
    match outputs.remove(key) {
        Some(Value::String(s)) => Some(s),
        _ => None,
    }
}

/// Extract a required boolean field from capability outputs.
pub fn take_bool(
    outputs: &mut wire::ValueMap,
    capability: &str,
    key: &str,
) -> Result<bool, String> {
    match outputs.remove(key) {
        Some(Value::Bool(b)) => Ok(b),
        _ => Err(format!("the {capability} capability returned no {key}")),
    }
}

/// Extract an optional boolean field from capability outputs.
pub fn take_opt_bool(outputs: &mut wire::ValueMap, key: &str) -> Option<bool> {
    match outputs.remove(key) {
        Some(Value::Bool(b)) => Some(b),
        _ => None,
    }
}

/// Extract a required numeric field from capability outputs.
pub fn take_number(
    outputs: &mut wire::ValueMap,
    capability: &str,
    key: &str,
) -> Result<f64, String> {
    match outputs.remove(key) {
        Some(Value::Number(n)) => Ok(n),
        _ => Err(format!("the {capability} capability returned no {key}")),
    }
}

/// Extract an optional numeric field from capability outputs.
pub fn take_opt_number(outputs: &mut wire::ValueMap, key: &str) -> Option<f64> {
    match outputs.remove(key) {
        Some(Value::Number(n)) => Some(n),
        _ => None,
    }
}

/// Extract a required array value from capability outputs.
pub fn take_array(
    outputs: &mut wire::ValueMap,
    capability: &str,
    key: &str,
) -> Result<Value, String> {
    match outputs.remove(key) {
        Some(val @ Value::Array(_)) => Ok(val),
        _ => Err(format!("the {capability} capability returned no {key}")),
    }
}

/// Extract an optional array value from capability outputs.
pub fn take_opt_array(outputs: &mut wire::ValueMap, key: &str) -> Option<Value> {
    match outputs.remove(key) {
        Some(val @ Value::Array(_)) => Some(val),
        _ => None,
    }
}

/// Extract a required image payload from capability outputs.
pub fn take_image(
    outputs: &mut wire::ValueMap,
    capability: &str,
    key: &str,
) -> Result<ImageData, String> {
    match outputs.remove(key) {
        Some(Value::Image(img)) => Ok(img),
        _ => Err(format!("the {capability} capability returned no {key}")),
    }
}

/// Copy the capability called `name` out of the host table into this process.
pub fn install_from_host(api: &nodeflow_plugin_abi::HostApi, name: &str) -> bool {
    let Some(get) = api.capability_get else {
        return false;
    };
    let Ok(name_c) = CString::new(name) else {
        return false;
    };
    let capability = get(name_c.as_ptr());
    if capability.is_null() {
        return false;
    }
    match unsafe { CapabilityClient::from_raw(capability) } {
        Ok(client) => try_install(name, client).is_ok(),
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::c_void;

    #[test]
    fn from_raw_rejects_null_and_truncated_vtable() {
        assert!(unsafe { CapabilityClient::from_raw(std::ptr::null()) }.is_err());

        let truncated_vtable = VtableHeader {
            abi_version: ABI_VERSION,
            size: std::mem::size_of::<VtableHeader>(),
        };
        let cap = Capability {
            name: c"test".as_ptr(),
            version: ABI_VERSION,
            size: std::mem::size_of::<Capability>(),
            vtable: (&truncated_vtable as *const VtableHeader).cast::<c_void>(),
        };
        let err = unsafe { CapabilityClient::from_raw(&cap) }.err().unwrap();
        assert!(err.contains("too small"));

        let small_cap = CapabilityHeader {
            name: c"test".as_ptr(),
            version: ABI_VERSION,
            size: std::mem::size_of::<CapabilityHeader>(),
        };
        let err =
            unsafe { CapabilityClient::from_raw((&small_cap as *const CapabilityHeader).cast()) }
                .err()
                .unwrap();
        assert!(err.contains("too small"));
    }

    #[test]
    fn shared_output_extractors_validate_types_and_defaults() {
        let mut map = wire::ValueMap::new();
        map.insert("s".into(), Value::String("hi".into()));
        map.insert("b".into(), Value::Bool(true));
        map.insert("n".into(), Value::Number(42.5));
        map.insert("a".into(), Value::array(vec![Value::Number(1.0)]));
        map.insert(
            "img".into(),
            Value::Image(ImageData::new(1, 1, 4, vec![0, 0, 0, 255])),
        );

        assert_eq!(take_string(&mut map, "demo", "s").unwrap(), "hi");
        assert!(take_string(&mut map, "demo", "s")
            .unwrap_err()
            .contains("demo capability returned no s"));
        assert!(take_bool(&mut map, "demo", "b").unwrap());
        assert_eq!(take_opt_bool(&mut map, "b"), None);
        assert_eq!(take_number(&mut map, "demo", "n").unwrap(), 42.5);
        assert_eq!(take_opt_number(&mut map, "n"), None);
        assert!(matches!(
            take_array(&mut map, "demo", "a").unwrap(),
            Value::Array(_)
        ));
        assert_eq!(take_opt_array(&mut map, "a"), None);
        assert_eq!(take_image(&mut map, "demo", "img").unwrap().width, 1);
        assert!(take_image(&mut map, "demo", "img").is_err());
        assert_eq!(take_opt_string(&mut map, "missing"), None);
    }
}
