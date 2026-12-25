//! The page with the players of Spotify, SoundCloud and YouTube.
//!
//! These players come with scripts from the services. The page therefore has
//! an address of its own: the browser keeps it apart from the interface, and
//! Tauri refuses its commands. The two only exchange messages, see
//! `OnlinePlayer.tsx`.
//!
//! The address is made from Audify's identifier, which is how YouTube asks
//! desktop apps to say who they are. Without that, it refuses most music. It
//! only exists inside the window, and nothing is loaded from the internet.

use std::path::Path;

use tauri::{Runtime, WebviewWindow};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2_3, COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_DENY_CORS,
};
use windows::core::{Interface, HSTRING};

use crate::error::{Error, Result};

const HOST: &str = "app.audify.desktop";
const PAGE: &str = include_str!("player_page.html");

/// Makes the page available to a window, from a folder that holds nothing else.
pub fn serve<R: Runtime>(window: &WebviewWindow<R>, folder: &Path) -> Result<()> {
    std::fs::create_dir_all(folder)?;
    std::fs::write(folder.join("index.html"), PAGE)?;
    let folder = HSTRING::from(folder);
    window
        .with_webview(move |webview| {
            // SAFETY: this runs on the thread of the window, whose browser
            // stays alive for the call.
            let mapped = unsafe {
                webview.controller().CoreWebView2().and_then(|view| {
                    view.cast::<ICoreWebView2_3>()?.SetVirtualHostNameToFolderMapping(
                        &HSTRING::from(HOST),
                        &folder,
                        COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_DENY_CORS,
                    )
                })
            };
            if let Err(error) = mapped {
                log::error!("online player: {error}");
            }
        })
        .map_err(Error::from)
}
