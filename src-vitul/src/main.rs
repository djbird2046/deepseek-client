#[cfg(target_os = "macos")]
mod appearance;
#[cfg(target_os = "macos")]
mod desktop;
#[cfg(target_os = "macos")]
mod titlebar;
#[cfg(target_os = "macos")]
mod webkit;

#[cfg(not(target_os = "macos"))]
compile_error!("DeepSeek Client is a macOS app.");

#[cfg(target_os = "macos")]
fn main() {
    use tauri::webview::{PermissionKind, PermissionResponse};

    tauri::Builder::default()
        .setup(desktop::setup)
        .on_menu_event(desktop::on_menu_event)
        .on_permission_request(|webview, kind| match kind {
            PermissionKind::Microphone if webview.url().is_ok_and(|url| webkit::is_chat(&url)) => {
                PermissionResponse::Default
            }
            PermissionKind::Microphone | PermissionKind::Camera => PermissionResponse::Deny,
            _ => PermissionResponse::Default,
        })
        .run(tauri::generate_context!())
        .expect("failed to run DeepSeek Client");
}
