use tauri::Url;

/// Whether the window may go to an address. A course sits in a frame, and without this it could replace the whole window.
pub fn may_navigate(url: &Url) -> bool {
    let own = match url.scheme() {
        "tauri" => true,
        "http" | "https" => match url.host_str() {
            Some("tauri.localhost") => true,
            Some("localhost") => tauri::is_dev(),
            // WebView2 asks only about the window itself, and so does mac.rs. Linux also asks about the course's frame.
            Some("127.0.0.1") => cfg!(target_os = "linux"),
            _ => false,
        },
        _ => false,
    };
    own || url.as_str() == "about:blank"
}
