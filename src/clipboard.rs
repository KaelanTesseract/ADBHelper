//! Text on the Windows clipboard. eframe is built without its clipboard
//! feature, so `egui::Context::copy_text` does nothing in this app.

/// Puts `text` on the clipboard as Unicode text.
#[cfg(windows)]
pub fn copy_text(text: &str) -> Result<(), String> {
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{
        GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE,
    };
    use windows_sys::Win32::System::Ole::CF_UNICODETEXT;
    let wide = utf16_with_nul(text);
    let bytes = wide.len() * std::mem::size_of::<u16>();
    // SAFETY: plain Win32 clipboard calls; the global memory is handed to
    // the clipboard on success and freed here on failure.
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, bytes);
        if memory.is_null() {
            return Err("GlobalAlloc failed".into());
        }
        let target = GlobalLock(memory).cast::<u16>();
        if target.is_null() {
            GlobalFree(memory);
            return Err("GlobalLock failed".into());
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), target, wide.len());
        GlobalUnlock(memory);
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            GlobalFree(memory);
            return Err("the clipboard is in use".into());
        }
        EmptyClipboard();
        let placed = !SetClipboardData(u32::from(CF_UNICODETEXT), memory).is_null();
        CloseClipboard();
        if !placed {
            GlobalFree(memory);
            return Err("SetClipboardData failed".into());
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn copy_text(_: &str) -> Result<(), String> {
    Err("unsupported".into())
}

#[cfg_attr(not(windows), allow(dead_code))]
fn utf16_with_nul(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_utf16_with_a_closing_nul() {
        assert_eq!(utf16_with_nul("aä"), vec![0x61, 0xE4, 0]);
        assert_eq!(utf16_with_nul(""), vec![0]);
    }
}
