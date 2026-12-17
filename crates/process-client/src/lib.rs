//! Subprocess execution through the capability protocol.

use flow_core::Value;
use nodeflow_plugin_sdk::capability;
use nodeflow_plugin_sdk::wire::ValueMap;
use serde_json::json;

const NAME: &str = "process";

pub fn available() -> bool {
    capability::is_installed(NAME)
}

fn invoke(op: &str, params: serde_json::Value, inputs: ValueMap) -> Result<ValueMap, String> {
    capability::invoke_op(NAME, op, &params, &inputs)
}

pub struct ExecOutput {
    pub exit_code: f64,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
    pub duration_ms: f64,
}

pub fn exec(
    program: &str,
    args: Option<Value>,
    cwd: Option<&str>,
    stdin: Option<&str>,
    env_json: Option<&str>,
    timeout_ms: u64,
) -> Result<ExecOutput, String> {
    let mut inputs = ValueMap::new();
    if let Some(a) = args {
        inputs.insert("args".into(), a);
    }
    if let Some(s) = stdin {
        inputs.insert("stdin".into(), Value::String(s.to_string()));
    }
    let mut params = serde_json::Map::new();
    params.insert("program".into(), json!(program));
    params.insert("timeout_ms".into(), json!(timeout_ms));
    if let Some(dir) = cwd.filter(|s| !s.trim().is_empty()) {
        params.insert("cwd".into(), json!(dir));
    }
    if let Some(env) = env_json.filter(|s| !s.trim().is_empty()) {
        params.insert("env_json".into(), json!(env));
    }
    let mut out = invoke("exec", serde_json::Value::Object(params), inputs)?;
    let exit_code = capability::take_number(&mut out, NAME, "exit_code")?;
    let stdout = capability::take_opt_string(&mut out, "stdout").unwrap_or_default();
    let stderr = capability::take_opt_string(&mut out, "stderr").unwrap_or_default();
    let timed_out = capability::take_opt_bool(&mut out, "timed_out").unwrap_or(false);
    let duration_ms = capability::take_opt_number(&mut out, "duration_ms").unwrap_or(0.0);
    Ok(ExecOutput {
        exit_code,
        stdout,
        stderr,
        timed_out,
        duration_ms,
    })
}

pub fn which(program: &str) -> Result<(String, bool), String> {
    let mut out = invoke("which", json!({ "program": program }), ValueMap::new())?;
    let path = capability::take_opt_string(&mut out, "path").unwrap_or_default();
    let found = capability::take_opt_bool(&mut out, "found").unwrap_or(false);
    Ok((path, found))
}

pub fn env_get(name: &str, default_value: Option<&str>) -> Result<(String, bool), String> {
    let mut params = serde_json::Map::new();
    params.insert("name".into(), json!(name));
    if let Some(def) = default_value {
        params.insert("default_value".into(), json!(def));
    }
    let mut out = invoke(
        "env_get",
        serde_json::Value::Object(params),
        ValueMap::new(),
    )?;
    let value = capability::take_opt_string(&mut out, "value").unwrap_or_default();
    let exists = capability::take_opt_bool(&mut out, "exists").unwrap_or(false);
    Ok((value, exists))
}
