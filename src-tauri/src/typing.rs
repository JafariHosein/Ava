//! Cross-platform text output: clipboard plus Unicode typing into the focused app.

/// Copy text to the system clipboard.
pub fn copy_text(text: &str) -> Result<(), String> {
    let mut clipboard =
        arboard::Clipboard::new().map_err(|e| format!("به کلیپ‌بورد دسترسی نداشتیم: {e}"))?;
    clipboard
        .set_text(text.to_string())
        .map_err(|e| format!("کپی تو کلیپ‌بورد نشد: {e}"))
}

/// Prepare text for direct typing. Newlines and tabs become spaces so dictation can never
/// accidentally press Enter in a chat box; control characters are dropped.
pub fn sanitize_for_typing(text: &str, append_space: bool) -> String {
    let mut output = String::with_capacity(text.len() + 1);
    let mut last_was_space = true;
    for ch in text.chars() {
        let mapped = match ch {
            '\r' | '\n' | '\t' | '\u{2028}' | '\u{2029}' => ' ',
            c if c.is_control() => continue,
            c => c,
        };
        if mapped == ' ' {
            if !last_was_space {
                output.push(' ');
                last_was_space = true;
            }
        } else {
            output.push(mapped);
            last_was_space = false;
        }
    }
    while output.ends_with(' ') {
        output.pop();
    }
    if append_space && !output.is_empty() {
        output.push(' ');
    }
    output
}

/// Type Unicode text into whatever window currently has keyboard focus.
pub fn type_text(text: &str) -> Result<(), String> {
    if text.is_empty() {
        return Ok(());
    }
    platform::type_text(text)
}

#[cfg(target_os = "windows")]
mod platform {
    use std::time::Duration;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE,
    };

    /// Sends each UTF-16 code unit as a Unicode key press using SendInput. No keyboard layout
    /// or clipboard is touched, so Persian text lands exactly as produced by the model.
    pub fn type_text(text: &str) -> Result<(), String> {
        let units: Vec<u16> = text.encode_utf16().collect();
        // Small batches keep individual SendInput calls cheap and let target apps keep up.
        for chunk in units.chunks(32) {
            let mut inputs: Vec<INPUT> = Vec::with_capacity(chunk.len() * 2);
            for &unit in chunk {
                for flags in [KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP] {
                    inputs.push(INPUT {
                        r#type: INPUT_KEYBOARD,
                        Anonymous: INPUT_0 {
                            ki: KEYBDINPUT {
                                wVk: 0,
                                wScan: unit,
                                dwFlags: flags,
                                time: 0,
                                dwExtraInfo: 0,
                            },
                        },
                    });
                }
            }
            let size = std::mem::size_of::<INPUT>() as i32;
            // SAFETY: `inputs` is a valid, properly sized array of INPUT for the duration of the call.
            let sent = unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), size) };
            if sent != inputs.len() as u32 {
                let error = std::io::Error::last_os_error();
                return Err(format!(
                    "فرستادن متن به پنجرهٔ فعال نشد (خطای ویندوز: {error})"
                ));
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        Ok(())
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use std::time::Duration;

    /// Translate a Unicode scalar to an X11 keysym. Latin-1 keysyms match their code point;
    /// all other characters use the Unicode keysym range 0x01000000 + codepoint.
    pub fn unicode_keysym(ch: char) -> u32 {
        let cp = ch as u32;
        if (0x20..=0x7e).contains(&cp) || (0xa0..=0xff).contains(&cp) {
            cp
        } else {
            0x0100_0000 | cp
        }
    }

    /// Types through XTEST on X11 by temporarily binding a free keycode to each character's
    /// keysym and sending a press/release pair.
    pub fn type_text(text: &str) -> Result<(), String> {
        use x11rb::connection::Connection;
        use x11rb::protocol::xproto::ConnectionExt as _;
        use x11rb::protocol::xtest::ConnectionExt as _;
        use x11rb::wrapper::ConnectionExt as _;

        if std::env::var_os("DISPLAY").is_none() {
            return Err("نشست گرافیکی X11 در دسترس نیست (روی Wayland کار نمی‌کنه).".to_string());
        }

        let (conn, screen_num) = x11rb::connect(None)
            .map_err(|e| format!("به سرور نمایشگر X11 وصل نشدیم: {e}"))?;
        let setup = conn.setup();
        let min_keycode = setup.min_keycode;
        let max_keycode = setup.max_keycode;
        let keycode_count = (max_keycode - min_keycode + 1) as u8;
        let mapping = conn
            .get_keyboard_mapping(min_keycode, keycode_count)
            .map_err(|e| format!("خوندن نقشهٔ کلید X11 نشد: {e}"))?
            .reply()
            .map_err(|e| format!("خوندن نقشهٔ کلید X11 نشد: {e}"))?;

        let per = mapping.keysyms_per_keycode as usize;
        let mut spare: Option<u8> = None;
        if per > 0 {
            for keycode in min_keycode..=max_keycode {
                let start = (keycode - min_keycode) as usize * per;
                if let Some(slice) = mapping.keysyms.get(start..start + per) {
                    if slice.iter().all(|&sym| sym == 0) {
                        spare = Some(keycode);
                        break;
                    }
                }
            }
        }
        let keycode = spare.ok_or_else(|| "کلید آزادی تو نقشهٔ صفحه‌کلید X11 پیدا نشد.".to_string())?;
        let root = setup
            .roots
            .get(screen_num)
            .map(|screen| screen.root)
            .ok_or_else(|| "صفحهٔ نمایش X11 پیدا نشد.".to_string())?;

        // X11 event codes: KeyPress = 2, KeyRelease = 3.
        const KEY_PRESS: u8 = 2;
        const KEY_RELEASE: u8 = 3;

        let mut result = Ok(());
        for ch in text.chars() {
            if ch.is_control() {
                continue;
            }
            let keysym = unicode_keysym(ch);
            let mapping_result = conn
                .change_keyboard_mapping(1, keycode, 4, &[keysym, keysym, keysym, keysym])
                .map_err(|e| format!("عوض کردن نقشهٔ کلید X11 نشد: {e}"))
                .and_then(|cookie| {
                    cookie
                        .check()
                        .map_err(|e| format!("عوض کردن نقشهٔ کلید X11 نشد: {e}"))
                });
            if let Err(err) = mapping_result {
                result = Err(err);
                break;
            }
            if let Err(e) = conn.sync() {
                result = Err(format!("فرستادن کلید به X11 نشد: {e}"));
                break;
            }
            // Give the X server and toolkit a moment to notice the new mapping.
            std::thread::sleep(Duration::from_millis(5));

            let press = conn
                .xtest_fake_input(KEY_PRESS, keycode, 0, root, 0, 0, 0)
                .map_err(|e| e.to_string())
                .and_then(|cookie| cookie.check().map_err(|e| e.to_string()));
            let release = conn
                .xtest_fake_input(KEY_RELEASE, keycode, 0, root, 0, 0, 0)
                .map_err(|e| e.to_string())
                .and_then(|cookie| cookie.check().map_err(|e| e.to_string()));
            let synced = conn.sync().map_err(|e| e.to_string());
            if let Err(e) = press.and(release).and(synced) {
                result = Err(format!("فرستادن کلید به X11 نشد: {e}"));
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }

        // Free the temporary keycode again.
        let _ = conn.change_keyboard_mapping(1, keycode, 4, &[0, 0, 0, 0]);
        let _ = conn.sync();
        result
    }
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
mod platform {
    pub fn type_text(_text: &str) -> Result<(), String> {
        Err("تایپ مستقیم روی این سیستم‌عامل کار نمی‌کنه.".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_collapses_newlines_and_controls() {
        assert_eq!(sanitize_for_typing("سلام\nدنیا", false), "سلام دنیا");
        assert_eq!(sanitize_for_typing("  یک\tدو\r\nسه  ", true), "یک دو سه ");
        assert_eq!(sanitize_for_typing("می\u{200c}روم", false), "می\u{200c}روم");
        assert_eq!(sanitize_for_typing("   \n ", true), "");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn keysyms_follow_x11_unicode_rules() {
        assert_eq!(platform::unicode_keysym('A'), 0x41);
        assert_eq!(platform::unicode_keysym('ش'), 0x0100_0634);
    }
}
