//! Stable C ABI contract between the NodeFlow host and dynamically loaded
//! node plugins.
//!
//! Nothing in this crate may contain Rust-only types: a plugin compiled by a
//! different toolchain must be able to speak this interface. Values cross the
//! boundary as a framed byte buffer (images as raw RGBA, other values as
//! JSON); catalogs and parameters as UTF-8 JSON.

use core::ffi::{c_char, c_void};

/// major << 16 | minor. A host refuses plugins with a different major.
pub const ABI_VERSION: u32 = 1 << 16;

/// Symbol every plugin cdylib exports.
pub const ENTRY_SYMBOL: &str = "nodeflow_plugin_entry";

/// Port type codes carried by FfiValue.port_type.
pub mod port_type {
    pub const IMAGE: u32 = 0;
    pub const NUMBER: u32 = 1;
    pub const STRING: u32 = 2;
    pub const BOOL: u32 = 3;
    pub const COLOR: u32 = 4;
    pub const RECT: u32 = 5;
    pub const POINT: u32 = 6;
    pub const FRAME: u32 = 7;
    pub const MATCH: u32 = 8;
    pub const TEMPLATE_MATCHES: u32 = 9;
    pub const POINTS: u32 = 10;
    pub const NUMBERS: u32 = 11;
    pub const AFFINE: u32 = 12;
}

/// Status codes returned by PluginApi.process.
pub mod status {
    pub const OK: i32 = 0;
    pub const ERROR: i32 = 1;
    pub const UNSUPPORTED: i32 = 2;
    pub const PANIC: i32 = 3;
}

/// One value on the wire. Reserved for a future zero-copy call path;
/// ABI v1 exchanges a single framed request and response buffer instead.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FfiValue {
    /// UTF-8, NUL terminated port name. Owned by the sender.
    pub port: *const c_char,
    pub port_type: u32,
    pub ptr: *mut u8,
    pub len: usize,
    pub width: u32,
    pub height: u32,
    pub channels: u8,
    /// Reserved padding: this struct may only ever grow at the end.
    pub reserved: u32,
}

/// Host-provided services. The size field lets the host grow the struct
/// without breaking plugins compiled against an older revision.
#[repr(C)]
pub struct HostApi {
    pub abi_version: u32,
    pub size: usize,
    pub log: Option<extern "C" fn(level: u32, message: *const c_char)>,
    pub alloc: Option<extern "C" fn(len: usize) -> *mut u8>,
    pub free: Option<extern "C" fn(ptr: *mut u8, len: usize)>,
    /// Capability negotiation: opencv, filesystem, network. A plugin whose
    /// manifest lists a capability the host cannot provide must not register
    /// the nodes that need it.
    pub capability_get: Option<extern "C" fn(name: *const c_char) -> *const Capability>,
}

/// A named, versioned capability table. The ABI never dereferences vtable;
/// the capability itself defines its layout.
#[repr(C)]
pub struct Capability {
    pub name: *const c_char,
    pub version: u32,
    pub size: usize,
    pub vtable: *const c_void,
}

/// The table a plugin exports under ENTRY_SYMBOL.
#[repr(C)]
pub struct PluginApi {
    pub abi_version: u32,
    pub size: usize,
    pub init: Option<extern "C" fn(host: *const HostApi) -> i32>,
    /// Returns { "manifest": ..., "nodes": [...], "cacheable": [...] } as
    /// UTF-8 JSON. The caller frees it with free_string.
    pub catalog_json: Option<extern "C" fn() -> *mut c_char>,
    /// process(kind, params_json, request, request_len, response_out,
    /// response_len_out) -> status. The response buffer is owned by the plugin
    /// and must be released with free_buffer.
    pub process: Option<
        extern "C" fn(
            kind: *const c_char,
            params_json: *const c_char,
            request: *const u8,
            request_len: usize,
            response: *mut *mut u8,
            response_len: *mut usize,
        ) -> i32,
    >,
    pub free_string: Option<extern "C" fn(value: *mut c_char)>,
    pub free_buffer: Option<extern "C" fn(ptr: *mut u8, len: usize)>,
    pub shutdown: Option<extern "C" fn()>,
}

/// Prefix shared by versioned host and plugin API tables.
#[repr(C)]
struct ApiHeader {
    abi_version: u32,
    size: usize,
}

unsafe fn check_header<T>(pointer: *const T) -> Result<(), &'static str> {
    if pointer.is_null() {
        return Err("API pointer is null");
    }
    if (pointer as usize) % core::mem::align_of::<T>() != 0 {
        return Err("API pointer is unaligned");
    }
    // SAFETY: callers guarantee a readable, aligned API prefix. Do not form
    // a reference to the full table until its advertised size is checked.
    let header = unsafe { &*pointer.cast::<ApiHeader>() };
    if header.abi_version >> 16 != ABI_VERSION >> 16 {
        return Err("API major version is incompatible");
    }
    if header.size < core::mem::size_of::<T>() {
        return Err("API table is too small");
    }
    Ok(())
}

impl PluginApi {
    /// Check the prefix before reading the current plugin table layout.
    ///
    /// # Safety
    /// A non-null pointer must be aligned and readable for the API prefix;
    /// if its size is sufficient, it must be readable for this table. The
    /// owner must keep the table and its library alive for the returned lifetime.
    pub unsafe fn from_raw<'a>(pointer: *const Self) -> Result<&'a Self, &'static str> {
        // SAFETY: required by the caller; check_header reads only the prefix.
        unsafe {
            check_header(pointer)?;
        }
        // SAFETY: size/version have been checked and the caller owns validity.
        Ok(unsafe { &*pointer })
    }
}

impl HostApi {
    /// Check the prefix before reading the current host table layout.
    ///
    /// # Safety
    /// The pointer validity and lifetime requirements are the same as
    /// [`PluginApi::from_raw`], applied to a host table.
    pub unsafe fn from_raw<'a>(pointer: *const Self) -> Result<&'a Self, &'static str> {
        // SAFETY: required by the caller; check_header reads only the prefix.
        unsafe {
            check_header(pointer)?;
        }
        // SAFETY: size/version have been checked and the caller owns validity.
        Ok(unsafe { &*pointer })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncated_tables_are_rejected_before_reading_function_pointers() {
        let header = ApiHeader {
            abi_version: ABI_VERSION,
            size: core::mem::size_of::<ApiHeader>(),
        };
        // SAFETY: the prefix exists; its small size prevents any full-table read.
        assert!(unsafe { PluginApi::from_raw((&header as *const ApiHeader).cast()) }.is_err());
        // SAFETY: as above, for the host layout.
        assert!(unsafe { HostApi::from_raw((&header as *const ApiHeader).cast()) }.is_err());
    }

    #[test]
    fn null_and_incompatible_tables_are_rejected() {
        // SAFETY: null is handled before dereferencing.
        assert!(unsafe { PluginApi::from_raw(core::ptr::null()) }.is_err());
        let header = ApiHeader {
            abi_version: 2 << 16,
            size: core::mem::size_of::<PluginApi>(),
        };
        // SAFETY: the incompatible prefix prevents any full-table read.
        assert!(unsafe { PluginApi::from_raw((&header as *const ApiHeader).cast()) }.is_err());
    }

    #[test]
    fn abi_version_is_major_one_minor_zero() {
        assert_eq!(ABI_VERSION >> 16, 1);
        assert_eq!(ABI_VERSION & 0xffff, 0);
    }

    #[test]
    fn pointer_sized_fields_match_the_platform() {
        assert_eq!(
            core::mem::size_of::<usize>(),
            core::mem::size_of::<*const c_void>()
        );
    }
}
