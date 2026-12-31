use tauri::Url;
use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};

pub(crate) fn source_url(raw: &str) -> Option<Url> {
    if raw.len() > 8192 || raw.chars().any(char::is_control) {
        return None;
    }
    let url = Url::parse(raw).ok()?;
    (matches!(url.scheme(), "http" | "https")
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}

#[tauri::command]
pub fn open_source(href: String) -> Result<(), ()> {
    let url = source_url(&href).ok_or(())?;
    let wide: Vec<u16> = url.as_str().encode_utf16().chain([0]).collect();
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            windows_sys::core::w!("open"),
            wide.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize > 32 {
        Ok(())
    } else {
        Err(())
    }
}

#[test]
fn only_web_links() {
    for url in [
        "file:///C:/a",
        "javascript:alert(1)",
        "https://example.org@bad.test",
        "//bad.test",
        "ms-settings:about",
        "http://example.org\n",
    ] {
        assert!(source_url(url).is_none());
    }
    assert!(source_url("https://example.org/page?a=1&b=2#result").is_some());
}
