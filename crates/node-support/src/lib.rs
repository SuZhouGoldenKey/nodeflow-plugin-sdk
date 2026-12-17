//! Pure building blocks for NodeFlow node packages.
//!
//! Values, parameter readers and the closure-based Processor adapter. This
//! crate deliberately does not depend on the image crate, so data-only
//! packages can use it without pulling in any pixel code. Pixel helpers live
//! in image-support.

pub mod convert;

pub use convert::*;

use std::collections::HashMap;
use std::sync::Arc;

use flow_core::{CoordinateFrame, ImageData, OutputMap, Processor, Rect, Value};

// ---------------------------------------------------------------------------
// Processor helpers
// ---------------------------------------------------------------------------

pub struct FnProcessor<F> {
    f: F,
    cacheable: bool,
}

impl<F> Processor for FnProcessor<F>
where
    F: Fn(&HashMap<String, Value>, &serde_json::Value) -> Result<HashMap<String, Value>, String>
        + Send
        + Sync,
{
    fn process(
        &self,
        inputs: &HashMap<String, Value>,
        params: &serde_json::Value,
    ) -> Result<HashMap<String, Value>, String> {
        (self.f)(inputs, params)
    }

    fn cacheable(&self) -> bool {
        self.cacheable
    }
}

pub fn fn_processor<F>(f: F) -> Arc<dyn Processor>
where
    F: Fn(&HashMap<String, Value>, &serde_json::Value) -> Result<HashMap<String, Value>, String>
        + Send
        + Sync
        + 'static,
{
    Arc::new(FnProcessor { f, cacheable: true })
}

/// Wrap a processor with side effects (files, network, stdout) so the engine
/// never memoizes its output.
pub fn fn_processor_uncached<F>(f: F) -> Arc<dyn Processor>
where
    F: Fn(&HashMap<String, Value>, &serde_json::Value) -> Result<HashMap<String, Value>, String>
        + Send
        + Sync
        + 'static,
{
    Arc::new(FnProcessor {
        f,
        cacheable: false,
    })
}

pub fn single(name: &str, value: Value) -> OutputMap {
    let mut map = HashMap::new();
    map.insert(name.to_string(), value);
    map
}

pub fn json_object() -> serde_json::Value {
    serde_json::Value::Object(serde_json::Map::new())
}

pub fn optional_image(
    inputs: &HashMap<String, Value>,
    name: &str,
) -> Result<Option<ImageData>, String> {
    match inputs.get(name) {
        Some(value) => Ok(Some(as_image(value)?)),
        None => Ok(None),
    }
}

pub fn rect_to_global_rect(frame: CoordinateFrame, rect: Rect) -> Rect {
    let angle = frame.angle.to_radians();
    let cos = angle.cos();
    let sin = angle.sin();
    let cx = rect.x as f64 + rect.width as f64 / 2.0;
    let cy = rect.y as f64 + rect.height as f64 / 2.0;
    let gx = frame.origin.x as f64 + cx * cos - cy * sin;
    let gy = frame.origin.y as f64 + cx * sin + cy * cos;
    Rect {
        x: (gx - rect.width as f64 / 2.0).round() as i32,
        y: (gy - rect.height as f64 / 2.0).round() as i32,
        width: rect.width,
        height: rect.height,
    }
}

pub fn rect_to_local_rect(frame: CoordinateFrame, rect: Rect) -> Rect {
    let angle = (-frame.angle).to_radians();
    let cos = angle.cos();
    let sin = angle.sin();
    let cx = rect.x as f64 + rect.width as f64 / 2.0 - frame.origin.x as f64;
    let cy = rect.y as f64 + rect.height as f64 / 2.0 - frame.origin.y as f64;
    let lx = cx * cos - cy * sin;
    let ly = cx * sin + cy * cos;
    Rect {
        x: (lx - rect.width as f64 / 2.0).round() as i32,
        y: (ly - rect.height as f64 / 2.0).round() as i32,
        width: rect.width,
        height: rect.height,
    }
}
