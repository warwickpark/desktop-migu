//! Computer-local calendar checks used for seasonal presentation.

/// Only December 25 has a tray setting. The year scopes the user's opt-out.
pub fn christmas_year() -> Option<i32> {
    let (year, month, day) = local_date()?;
    christmas_on(year, month, day)
}

fn christmas_on(year: i32, month: u16, day: u16) -> Option<i32> {
    (month == 12 && day == 25).then_some(year)
}

#[cfg(unix)]
fn local_date() -> Option<(i32, u16, u16)> {
    // `localtime_r` uses the user's configured time zone and is thread-safe.
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        if now == -1 {
            return None;
        }
        let mut local: libc::tm = std::mem::zeroed();
        (!libc::localtime_r(&now, &mut local).is_null()).then_some((
            local.tm_year + 1900,
            (local.tm_mon + 1) as u16,
            local.tm_mday as u16,
        ))
    }
}

#[cfg(target_os = "windows")]
fn local_date() -> Option<(i32, u16, u16)> {
    #[derive(Default)]
    #[repr(C)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLocalTime(system_time: *mut SystemTime);
    }

    let mut local = SystemTime::default();
    unsafe { GetLocalTime(&mut local) };
    Some((local.year.into(), local.month, local.day))
}

#[cfg(not(any(unix, target_os = "windows")))]
fn local_date() -> Option<(i32, u16, u16)> {
    None
}

#[cfg(test)]
mod tests {
    use super::christmas_on;

    #[test]
    fn matches_only_christmas_day() {
        assert_eq!(christmas_on(2026, 12, 24), None);
        assert_eq!(christmas_on(2026, 12, 25), Some(2026));
        assert_eq!(christmas_on(2026, 12, 26), None);
        assert_eq!(christmas_on(2027, 1, 25), None);
        assert_eq!(christmas_on(2027, 12, 25), Some(2027));
    }
}
