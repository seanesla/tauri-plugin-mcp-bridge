// WebView/browser navigation commands for MCP bridge
// Implements: browser_navigate, browser_state, browser_execute, browser_tabs

use tauri::{AppHandle, Emitter, Manager, Runtime, Url, WebviewWindowBuilder};
use serde_json::{json, Value};

/// Navigate webview to URL
/// Params: { url: string, label?: string, wait_until?: string }
pub async fn navigate<R: Runtime>(app: &AppHandle<R>, params: &Value) -> Result<Value, String> {
    let url_str = params.get("url")
        .and_then(|v| v.as_str())
        .ok_or("Missing required parameter: url")?;
    let label = params.get("label")
        .and_then(|v| v.as_str());

    // Parse URL
    let url = Url::parse(url_str)
        .map_err(|e| format!("Invalid URL: {}", e))?;

    // Get window (use first window if label not provided)
    let window = super::get_window(app, label)?;

    // Navigate
    window.navigate(url)
        .map_err(|e| format!("Navigation failed: {}", e))?;

    Ok(json!({"navigated": true, "url": url_str}))
}

/// Get current browser/webview state
/// Params: { label?: string }
/// Returns: { url, title, window_state }
pub async fn state<R: Runtime>(app: &AppHandle<R>, params: &Value) -> Result<Value, String> {
    let label = params.get("label").and_then(|v| v.as_str());

    // Get window
    let window = super::get_window(app, label)?;

    // Get URL
    let url = window.url()
        .map_err(|e| format!("Failed to get URL: {}", e))?;

    // Get window state
    let is_focused = window.is_focused().unwrap_or(false);
    let is_visible = window.is_visible().unwrap_or(false);
    let is_minimized = window.is_minimized().unwrap_or(false);

    Ok(json!({
        "url": url.to_string(),
        "label": window.label(),
        "focused": is_focused,
        "visible": is_visible,
        "minimized": is_minimized
    }))
}

/// Execute JavaScript in webview (fire-and-forget)
/// Params: { code: string, label?: string }
pub async fn execute<R: Runtime>(app: &AppHandle<R>, params: &Value) -> Result<Value, String> {
    let code = params.get("code")
        .and_then(|v| v.as_str())
        .ok_or("Missing required parameter: code")?;
    let label = params.get("label").and_then(|v| v.as_str());

    // Emit event globally to execute JavaScript in page context (not init context)
    // Tauri 2.0: window.eval() executes in isolated context without DOM access
    // Using app.emit() instead of window.emit() to ensure event reaches all windows
    app.emit("mcp-execute-js", code)
        .map_err(|e| format!("Failed to emit execute event: {}", e))?;

    Ok(json!({"executed": true}))
}

/// Manage "tabs" (mapped to windows in Tauri)
/// Params: { action: "list"|"create"|"close"|"switch", index?: number, url?: string, label?: string }
pub async fn tabs<R: Runtime>(app: &AppHandle<R>, params: &Value) -> Result<Value, String> {
    let action = params.get("action")
        .and_then(|v| v.as_str())
        .ok_or("Missing required parameter: action")?;

    match action {
        "list" => {
            // List all windows (tabs)
            let windows = app.webview_windows();
            let tabs: Vec<Value> = windows.iter().enumerate().map(|(index, (label, window))| {
                let url = window.url().ok().map(|u| u.to_string()).unwrap_or_default();
                json!({
                    "index": index,
                    "label": label,
                    "url": url,
                    "focused": window.is_focused().unwrap_or(false)
                })
            }).collect();

            Ok(json!(tabs))
        }
        "create" => {
            // Create new window (tab)
            let url = params.get("url")
                .and_then(|v| v.as_str())
                .unwrap_or("about:blank");

            // Generate label (from param or auto-generate)
            let generated_label = format!("window-{}", std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs());
            let label = params.get("label")
                .and_then(|v| v.as_str())
                .unwrap_or(&generated_label);

            // Parse URL
            let parsed_url = Url::parse(url)
                .map_err(|e| format!("Invalid URL: {}", e))?;

            // Create new window
            WebviewWindowBuilder::new(app, label, tauri::WebviewUrl::External(parsed_url))
                .build()
                .map_err(|e| format!("Failed to create window: {}", e))?;

            Ok(json!({"created": true, "label": label}))
        }
        "close" => {
            // Close window by label
            let label = params.get("label")
                .and_then(|v| v.as_str())
                .ok_or("Missing required parameter: label")?;

            let window = super::get_window(app, Some(label))?;

            window.close()
                .map_err(|e| format!("Failed to close window: {}", e))?;

            Ok(json!({"closed": true, "label": label}))
        }
        "switch" => {
            // Switch focus to window by label or index
            let window = if let Some(label) = params.get("label").and_then(|v| v.as_str()) {
                super::get_window(app, Some(label))?
            } else if let Some(index) = params.get("index").and_then(|v| v.as_u64()) {
                let windows = app.webview_windows();
                windows
                    .values()
                    .nth(index as usize)
                    .cloned()
                    .ok_or(format!("Window index out of bounds: {}", index))?
            } else {
                return Err("Missing required parameter: label or index".to_string());
            };

            window.set_focus()
                .map_err(|e| format!("Failed to focus window: {}", e))?;

            // Verify focus succeeded
            let is_focused = window.is_focused()
                .map_err(|e| format!("Failed to verify focus: {}", e))?;

            if !is_focused {
                return Err("Failed to focus window: focus verification failed".to_string());
            }

            Ok(json!({"switched": true, "label": window.label(), "focused": is_focused}))
        }
        _ => Err(format!("Unknown action: {}", action))
    }
}
