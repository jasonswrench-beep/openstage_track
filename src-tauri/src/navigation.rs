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
    // A blank page belongs to whoever asked for it, so a course could fill it with a page of its own. Linux asks about the
    // course's frame too, which goes blank when a course closes.
    own || (cfg!(target_os = "linux") && url.as_str() == "about:blank")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_course_cannot_replace_the_window() {
        let may = |address: &str| may_navigate(&address.parse().unwrap());
        assert!(may("http://tauri.localhost/index.html"));
        assert!(!may("https://example.com/"));
        for address in ["about:blank", "http://127.0.0.1:8000/course/"] {
            assert_eq!(may(address), cfg!(target_os = "linux"), "{address}");
        }
    }
}
