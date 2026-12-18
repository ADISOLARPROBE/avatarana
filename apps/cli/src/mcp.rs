use avatarana_app::AvataranaApp;
use avatarana_domain::{AddDownloadRequest, DomainError, DownloadFilter, DownloadId};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::str::FromStr;

#[derive(Debug, Deserialize)]
struct JsonRpcRequest {
    jsonrpc: Option<String>,
    id: Option<Value>,
    method: String,
    #[serde(default)]
    params: Value,
}

#[derive(Debug, Serialize)]
struct JsonRpcResponse {
    jsonrpc: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<JsonRpcError>,
}

#[derive(Debug, Serialize)]
struct JsonRpcError {
    code: i64,
    message: String,
}

/// Runs a newline-delimited JSON-RPC 2.0 MCP server over stdin/stdout so AI coding agents
/// (Claude, Cursor, Antigravity, VS Code) can manage Avatarana downloads safely.
pub async fn run_mcp_stdio(app: &AvataranaApp) -> Result<(), DomainError> {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    for line_res in stdin.lock().lines() {
        let line = match line_res {
            Ok(l) => l,
            Err(_) => break,
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(resp) = handle_mcp_line(app, trimmed).await {
            let encoded = serde_json::to_string(&resp)
                .map_err(|e| DomainError::Internal(format!("MCP JSON encode failed: {e}")))?;
            let mut out = stdout.lock();
            if writeln!(out, "{encoded}").is_err() || out.flush().is_err() {
                break;
            }
        }
    }
    Ok(())
}

pub async fn handle_mcp_line(app: &AvataranaApp, raw: &str) -> Option<Value> {
    let req: JsonRpcRequest = match serde_json::from_str(raw) {
        Ok(r) => r,
        Err(err) => {
            return serde_json::to_value(JsonRpcResponse {
                jsonrpc: "2.0",
                id: None,
                result: None,
                error: Some(JsonRpcError {
                    code: -32700,
                    message: format!("Parse error: {err}"),
                }),
            })
            .ok();
        }
    };

    if req.jsonrpc.as_deref() != Some("2.0") && req.id.is_none() {
        return None;
    }

    // Notifications carry no `id` and expect no response in JSON-RPC 2.0.
    if req.id.is_none() && req.method.starts_with("notifications/") {
        return None;
    }

    let id = req.id.clone();
    let resp = match dispatch_method(app, &req.method, req.params).await {
        Ok(res) => JsonRpcResponse {
            jsonrpc: "2.0",
            id,
            result: Some(res),
            error: None,
        },
        Err((code, message)) => JsonRpcResponse {
            jsonrpc: "2.0",
            id,
            result: None,
            error: Some(JsonRpcError { code, message }),
        },
    };
    serde_json::to_value(resp).ok()
}

fn tool_definitions() -> Value {
    json!({
        "tools": [
            {
                "name": "add_download",
                "description": "Queue and start a verified HTTP/HTTPS download in Avatarana",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "url": { "type": "string" },
                        "fileName": { "type": "string" },
                        "segments": { "type": "integer", "minimum": 1, "maximum": 32 },
                        "expectedSha256": { "type": "string" }
                    },
                    "required": ["url"]
                }
            },
            {
                "name": "list_downloads",
                "description": "List recent downloads and their live statuses in Avatarana",
                "inputSchema": { "type": "object", "properties": {} }
            },
            {
                "name": "get_download_status",
                "description": "Get progress, speed, SHA-256 verification and output path for a download ID",
                "inputSchema": {
                    "type": "object",
                    "properties": { "downloadId": { "type": "string" } },
                    "required": ["downloadId"]
                }
            },
            {
                "name": "pause_download",
                "description": "Pause an active or queued download",
                "inputSchema": {
                    "type": "object",
                    "properties": { "downloadId": { "type": "string" } },
                    "required": ["downloadId"]
                }
            },
            {
                "name": "resume_download",
                "description": "Resume a paused download cleanly from persisted segments",
                "inputSchema": {
                    "type": "object",
                    "properties": { "downloadId": { "type": "string" } },
                    "required": ["downloadId"]
                }
            },
            {
                "name": "peek_zip",
                "description": "Inspect the file list inside a remote HTTP ZIP archive using Range requests without downloading the whole ZIP",
                "inputSchema": {
                    "type": "object",
                    "properties": { "url": { "type": "string" } },
                    "required": ["url"]
                }
            },
            {
                "name": "probe_huggingface_model",
                "description": "List files and LFS SHA-256 hashes for a Hugging Face repository",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "repo": { "type": "string" },
                        "mirrorBase": { "type": "string" }
                    },
                    "required": ["repo"]
                }
            }
        ]
    })
}

async fn dispatch_method(
    app: &AvataranaApp,
    method: &str,
    params: Value,
) -> Result<Value, (i64, String)> {
    match method {
        "initialize" => Ok(json!({
            "protocolVersion": "2024-11-05",
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "avatarana-mcp", "version": env!("CARGO_PKG_VERSION") }
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(tool_definitions()),
        "tools/call" => {
            let name = params
                .get("name")
                .and_then(|v| v.as_str())
                .ok_or((-32602, "missing tool name".to_string()))?;
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            match call_tool(app, name, args).await {
                Ok(val) => Ok(json!({
                    "content": [{ "type": "text", "text": serde_json::to_string_pretty(&val).unwrap_or_default() }],
                    "isError": false
                })),
                Err(err) => Ok(json!({
                    "content": [{ "type": "text", "text": err.to_string() }],
                    "isError": true
                })),
            }
        }
        other => Err((-32601, format!("Method '{other}' not found"))),
    }
}

async fn call_tool(app: &AvataranaApp, name: &str, args: Value) -> Result<Value, DomainError> {
    match name {
        "add_download" => {
            let url = args
                .get("url")
                .and_then(|v| v.as_str())
                .ok_or_else(|| DomainError::Validation("missing 'url'".into()))?;
            let valid = avatarana_security::validate_public_url(url)?;
            let dl = app
                .add_download(AddDownloadRequest {
                    url: valid.to_string(),
                    file_name: args
                        .get("fileName")
                        .and_then(|v| v.as_str())
                        .map(str::to_string),
                    output_dir: None,
                    category_id: None,
                    conflict_policy: None,
                    requested_segments: args
                        .get("segments")
                        .and_then(|v| v.as_u64())
                        .map(|n| n as u32),
                    expected_sha256: args
                        .get("expectedSha256")
                        .and_then(|v| v.as_str())
                        .map(str::to_string),
                    start_immediately: Some(true),
                    ..Default::default()
                })
                .await?;
            Ok(serde_json::to_value(dl).unwrap_or_default())
        }
        "list_downloads" => {
            let items = app.list_downloads(DownloadFilter::default()).await?;
            Ok(serde_json::to_value(items).unwrap_or_default())
        }
        "get_download_status" => {
            let id = parse_id(args.get("downloadId").and_then(|v| v.as_str()))?;
            let detail = app.get_download(id).await?;
            Ok(serde_json::to_value(detail).unwrap_or_default())
        }
        "pause_download" => {
            let id = parse_id(args.get("downloadId").and_then(|v| v.as_str()))?;
            let dl = app.pause_download(id).await?;
            Ok(serde_json::to_value(dl).unwrap_or_default())
        }
        "resume_download" => {
            let id = parse_id(args.get("downloadId").and_then(|v| v.as_str()))?;
            let dl = app.resume_download(id).await?;
            Ok(serde_json::to_value(dl).unwrap_or_default())
        }
        "peek_zip" => {
            let url = args
                .get("url")
                .and_then(|v| v.as_str())
                .ok_or_else(|| DomainError::Validation("missing 'url'".into()))?;
            let res = app.peek_remote_zip(url).await?;
            Ok(serde_json::to_value(res).unwrap_or_default())
        }
        "probe_huggingface_model" => {
            let repo = args
                .get("repo")
                .and_then(|v| v.as_str())
                .ok_or_else(|| DomainError::Validation("missing 'repo'".into()))?;
            let mirror = args
                .get("mirrorBase")
                .and_then(|v| v.as_str())
                .map(str::to_string);
            let res = app.probe_huggingface_model(repo, mirror, None).await?;
            Ok(serde_json::to_value(res).unwrap_or_default())
        }
        other => Err(DomainError::Validation(format!(
            "unknown MCP tool '{other}'"
        ))),
    }
}

fn parse_id(raw: Option<&str>) -> Result<DownloadId, DomainError> {
    let s = raw.ok_or_else(|| DomainError::Validation("missing 'downloadId'".into()))?;
    DownloadId::from_str(s.trim()).map_err(|_| DomainError::Validation(format!("invalid ID '{s}'")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[tokio::test]
    async fn mcp_initialize_lists_tools_and_handles_calls() {
        let dir = tempdir().unwrap();
        let app = AvataranaApp::open_in_memory(dir.path().to_path_buf())
            .await
            .unwrap();

        let init = handle_mcp_line(
            &app,
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
        )
        .await
        .unwrap();
        assert_eq!(init["result"]["serverInfo"]["name"], "avatarana-mcp");

        let tools = handle_mcp_line(
            &app,
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}"#,
        )
        .await
        .unwrap();
        assert!(tools["result"]["tools"].as_array().unwrap().len() >= 7);

        let list = handle_mcp_line(
            &app,
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"list_downloads","arguments":{}}}"#,
        )
        .await
        .unwrap();
        assert_eq!(list["result"]["isError"], false);

        // SSRF check via MCP add_download rejects 127.0.0.1
        let ssrf = handle_mcp_line(
            &app,
            r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"add_download","arguments":{"url":"http://127.0.0.1:8080/a.bin"}}}"#,
        )
        .await
        .unwrap();
        assert_eq!(ssrf["result"]["isError"], true);
    }
}
