use windows_sys::Win32::Globalization::{GetLocaleInfoEx, LOCALE_SDECIMAL, LOCALE_STHOUSAND};

fn locale_char(lctype: u32) -> Option<char> {
    let mut buffer = [0u16; 16];
    let len = unsafe {
        GetLocaleInfoEx(
            std::ptr::null(),
            lctype,
            buffer.as_mut_ptr(),
            buffer.len() as i32,
        )
    };
    if len <= 0 {
        return None;
    }
    let text = String::from_utf16_lossy(&buffer[..(len as usize).saturating_sub(1)]);
    text.chars().next()
}

pub fn locale_number_format() -> (char, char) {
    let decimal = locale_char(LOCALE_SDECIMAL).unwrap_or('.');
    let grouping = locale_char(LOCALE_STHOUSAND).unwrap_or(',');
    (decimal, grouping)
}
