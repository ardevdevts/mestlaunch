// Local-time formatting for clipboard timestamps.

pub fn format_local_datetime(timestamp: f64) -> String {
    use crate::core::clipboard::{format_datetime_parts, utc_datetime_parts, DateTimeParts};
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::Storage::FileSystem::FileTimeToLocalFileTime;
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    use windows_sys::Win32::System::Time::FileTimeToSystemTime;

    let to_parts = |time: &SYSTEMTIME| DateTimeParts {
        year: time.wYear as i32,
        month: time.wMonth as u32,
        day: time.wDay as u32,
        hour: time.wHour as u32,
        minute: time.wMinute as u32,
        second: time.wSecond as u32,
    };
    unsafe {
        let mut now_time: SYSTEMTIME = std::mem::zeroed();
        GetLocalTime(&mut now_time);
        let filetime_value = ((timestamp.max(0.0) + 11_644_473_600.0) * 10_000_000.0) as u64;
        let utc_filetime = FILETIME {
            dwLowDateTime: (filetime_value & 0xFFFF_FFFF) as u32,
            dwHighDateTime: (filetime_value >> 32) as u32,
        };
        let mut local_filetime: FILETIME = std::mem::zeroed();
        let mut local_time: SYSTEMTIME = std::mem::zeroed();
        if FileTimeToLocalFileTime(&utc_filetime, &mut local_filetime) != 0
            && FileTimeToSystemTime(&local_filetime, &mut local_time) != 0
        {
            format_datetime_parts(to_parts(&local_time), to_parts(&now_time))
        } else {
            format_datetime_parts(
                utc_datetime_parts(timestamp),
                utc_datetime_parts(crate::app::now_secs()),
            )
        }
    }
}
