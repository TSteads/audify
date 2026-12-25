//! Other music apps on this PC: whether they are installed, and links that
//! were copied in them.

use windows::core::{w, HSTRING};
use windows::Win32::Foundation::{ERROR_SUCCESS, HGLOBAL};
use windows::Win32::System::DataExchange::{
    CloseClipboard, GetClipboardData, OpenClipboard, RegisterClipboardFormatW,
};
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CLASSES_ROOT, RRF_RT_REG_SZ};

use crate::imports::lists::{self, SongList};
use crate::online::links;

const UNICODE_TEXT: u32 = 13;

/// Whether an app is registered for links such as `spotify:`.
pub fn opens(scheme: &str) -> bool {
    // SAFETY: both strings end with a zero and outlive the call.
    let found = unsafe {
        let key = HSTRING::from(scheme);
        RegGetValueW(HKEY_CLASSES_ROOT, &key, w!("URL Protocol"), RRF_RT_REG_SZ, None, None, None)
    };
    found == ERROR_SUCCESS
}

/// A playlist or the likes of one service, copied as a page in the browser or
/// as links in the service's app. `hint` says what to do when a page of that
/// service was copied that cannot be used.
#[derive(Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Copied {
    pub list: Option<SongList>,
    pub hint: Option<&'static str>,
}

pub fn copied_list(service: &str) -> Copied {
    let page = clipboard(html_format()).and_then(|data| read_html(&data));
    if let Some((html, source)) = &page {
        if let Some(list) = lists::from_page(html, source).filter(|l| l.service == service) {
            let hint = list.songs.is_empty().then_some(
                "No songs were found on that page. Wait until it has loaded, then copy it again.",
            );
            return Copied { list: Some(list).filter(|l| !l.songs.is_empty()), hint };
        }
    }
    let links = clipboard_text().map(|t| music_links(&t, Some(service), 5000)).unwrap_or_default();
    let list = lists::from_links(service, &links);
    let other_page = list.is_none()
        && page.is_some_and(|(_, source)| source.contains(&format!("{service}.com/")));
    let hint = other_page.then_some(match service {
        "spotify" => "Spotify’s website only copies the songs you can see. Copy them in the Spotify app instead.",
        _ => "That page is not a playlist. Open one of your playlists, or your likes, and copy that page.",
    });
    Copied { list, hint }
}

fn html_format() -> u32 {
    // SAFETY: the name is a constant that ends with a zero.
    unsafe { RegisterClipboardFormatW(w!("HTML Format")) }
}

/// Takes the page and its address out of what browsers put on the clipboard.
fn read_html(data: &[u8]) -> Option<(String, String)> {
    let text = String::from_utf8_lossy(data);
    let start = text.find('<')?;
    let source = text[..start].lines().find_map(|l| l.strip_prefix("SourceURL:"))?.trim();
    Some((text[start..].trim_end_matches('\0').to_string(), source.to_string()))
}

/// Music links on the clipboard, for one service or for all of them. Any other
/// text stays unread by the interface: it may be private.
pub fn copied_links(service: Option<&str>) -> Vec<String> {
    clipboard_text().map(|text| music_links(&text, service, 200)).unwrap_or_default()
}

fn music_links(text: &str, service: Option<&str>, most: usize) -> Vec<String> {
    text.split_whitespace()
        .filter(|word| word.starts_with("https://") || word.starts_with("spotify:"))
        .filter(|word| links::service(word).is_some_and(|s| service.is_none_or(|only| only == s)))
        .take(most)
        .map(String::from)
        .collect()
}

fn clipboard_text() -> Option<String> {
    let units: Vec<u16> =
        clipboard(UNICODE_TEXT)?.as_chunks().0.iter().map(|&pair| u16::from_le_bytes(pair)).collect();
    let end = units.iter().position(|&c| c == 0).unwrap_or(units.len());
    Some(String::from_utf16_lossy(&units[..end]))
}

fn clipboard(format: u32) -> Option<Vec<u8>> {
    // SAFETY: the clipboard stays open while its memory is read, the length is
    // the one Windows reports, and everything is released again.
    unsafe {
        OpenClipboard(None).ok()?;
        let data = GetClipboardData(format).ok().and_then(|handle| {
            let memory = HGLOBAL(handle.0);
            let bytes = GlobalLock(memory).cast::<u8>();
            if bytes.is_null() {
                return None;
            }
            let copy = std::slice::from_raw_parts(bytes, GlobalSize(memory)).to_vec();
            let _ = GlobalUnlock(memory);
            Some(copy)
        });
        let _ = CloseClipboard();
        data
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_music_links_are_taken_from_copied_text() {
        let text = "my password is hunter2 https://bank.example/account?id=1\n\
                    https://open.spotify.com/track/abc?si=1 spotify:track:def\r\n\
                    https://youtu.be/xyz https://soundcloud.com/me/song";
        assert_eq!(
            music_links(text, Some("spotify"), 200),
            ["https://open.spotify.com/track/abc?si=1", "spotify:track:def"]
        );
        assert_eq!(music_links(text, Some("youtube"), 200), ["https://youtu.be/xyz"]);
        assert_eq!(music_links(text, None, 200).len(), 4);
        assert!(music_links("nothing here", None, 200).is_empty());
    }

    #[test]
    fn copied_pages_name_their_address() {
        let copied = "Version:0.9\r\nStartHTML:0000000105\r\nSourceURL:https://soundcloud.com/you/likes\r\n<html><body>é</body></html>\0";
        let (html, source) = read_html(copied.as_bytes()).unwrap();
        assert_eq!(source, "https://soundcloud.com/you/likes");
        assert_eq!(html, "<html><body>é</body></html>");
        assert!(read_html(b"Version:0.9\r\n<p>no address</p>").is_none());
    }

    #[test]
    fn installed_apps_are_recognised() {
        assert!(opens("ms-settings"));
        assert!(!opens("audify-no-such-app"));
    }
}
