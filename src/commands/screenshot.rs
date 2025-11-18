// Screenshot command for MCP bridge
// Implements: browser_screenshot
// Uses 'screenshots' crate to capture window area and save to disk

use tauri::{AppHandle, Runtime};
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use image::ImageFormat;

/// Capture a screenshot of the specified window
/// Params: { label?: string, path?: string }
pub async fn capture<R: Runtime>(app: &AppHandle<R>, params: &Value) -> Result<Value, String> {
    let label = params.get("label").and_then(|v| v.as_str());
    let custom_path = params.get("path").and_then(|v| v.as_str());

    let window = super::get_window(app, label)?;

    // Get window geometry (physical pixels)
    let pos = window.outer_position().map_err(|e| format!("Failed to get window position: {}", e))?;
    let size = window.outer_size().map_err(|e| format!("Failed to get window size: {}", e))?;

    // Find the screen containing the window center
    let screens = screenshots::Screen::all().map_err(|e| format!("Failed to list screens: {}", e))?;
    
    let center_x = pos.x + (size.width as i32 / 2);
    let center_y = pos.y + (size.height as i32 / 2);

    let screen = screens.iter().find(|s| {
        let info = s.display_info;
        center_x >= info.x && center_x < (info.x + info.width as i32) &&
        center_y >= info.y && center_y < (info.y + info.height as i32)
    }).ok_or("Window is not visible on any screen")?;

    // Calculate coordinates relative to the screen
    // Note: screen.capture_area takes x, y relative to the screen's origin
    let rel_x = pos.x - screen.display_info.x;
    let rel_y = pos.y - screen.display_info.y;

    // Capture the area
    // We add a small safety check to ensure we don't capture negative dimensions
    if size.width == 0 || size.height == 0 {
        return Err("Window has zero width or height".to_string());
    }

    let image = screen.capture_area(rel_x, rel_y, size.width, size.height)
        .map_err(|e| format!("Screenshot capture failed: {}", e))?;

    // Determine save path
    let file_path = if let Some(p) = custom_path {
        PathBuf::from(p)
    } else {
        // Default to current working directory (project root)
        let mut path = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        path.push(format!("screenshot-{}.png", timestamp));
        path
    };

    // Convert to PNG buffer using image crate
    let buffer = {
        let mut buf = Vec::new();
        let dyn_img = image::DynamicImage::ImageRgba8(image);
        dyn_img.write_to(&mut std::io::Cursor::new(&mut buf), ImageFormat::Png)
            .map_err(|e| format!("Failed to encode PNG: {}", e))?;
        buf
    };

    // Write to disk
    fs::write(&file_path, buffer).map_err(|e| format!("Failed to save file: {}", e))?;

    Ok(json!({
        "path": file_path.to_string_lossy(),
        "width": size.width,
        "height": size.height
    }))
}
