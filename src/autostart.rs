//! Per-user startup registration. Only an explicit tray action writes it.
#[cfg(any(target_os = "macos", target_os = "linux"))]
use anyhow::Context;
use anyhow::Result;
#[cfg(any(target_os = "macos", target_os = "linux", windows))]
use std::env;

#[cfg(windows)]
pub use windows::{enabled, set_enabled};

// Other targets only have a windowed stage and no startup checkbox.
#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
pub fn enabled() -> Result<bool> {
    Ok(false)
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
pub fn set_enabled(_: bool) -> Result<()> {
    anyhow::bail!("Startup registration is unavailable on this platform")
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
use crate::strings::APP_ID;
#[cfg(any(target_os = "linux", windows, test))]
use crate::strings::PRODUCT;
#[cfg(any(target_os = "macos", target_os = "linux"))]
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn home() -> Result<PathBuf> {
    env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .context("HOME is not an absolute path")
}

#[cfg(target_os = "macos")]
fn path() -> Result<PathBuf> {
    Ok(home()?
        .join("Library/LaunchAgents")
        .join(format!("{APP_ID}.plist")))
}

#[cfg(target_os = "macos")]
fn entry(executable: &Path) -> Result<String> {
    let path = executable
        .to_str()
        .context("Invalid executable path")?
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    Ok(format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>{APP_ID}</string>
<key>ProgramArguments</key><array><string>{path}</string></array>
<key>RunAtLoad</key><true/>
</dict></plist>
"#
    ))
}

#[cfg(target_os = "linux")]
fn path() -> Result<PathBuf> {
    let config = match env::var_os("XDG_CONFIG_HOME").map(PathBuf::from) {
        Some(path) if path.is_absolute() => path,
        _ => home()?.join(".config"),
    };
    // Share one registration with tools/install-linux.sh --autostart.
    Ok(config.join("autostart").join(format!("{APP_ID}.desktop")))
}

#[cfg(target_os = "linux")]
use desktop_entry as entry;

#[cfg(any(target_os = "linux", all(test, target_os = "macos")))]
fn desktop_entry(executable: &Path) -> Result<String> {
    let path = executable.to_str().context("Invalid executable path")?;
    anyhow::ensure!(
        !path.contains(['\n', '\r', '=']),
        "Invalid desktop entry path"
    );
    // Escape the argument twice, first for Exec and then for the desktop file.
    let command = path
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('$', "\\$")
        .replace('`', "\\`")
        .replace('%', "%%")
        .replace('\\', "\\\\");
    Ok(format!(
        "[Desktop Entry]\nType=Application\nName={PRODUCT}\nExec=\"{command}\"\n"
    ))
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
pub fn enabled() -> Result<bool> {
    let file = path()?;
    #[cfg(target_os = "macos")]
    return Ok(file.try_exists()?);
    #[cfg(target_os = "linux")]
    match fs::read_to_string(file) {
        Ok(text) => Ok(!text.lines().any(|line| {
            matches!(
                line.trim(),
                "Hidden=true" | "X-GNOME-Autostart-enabled=false"
            )
        })),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
pub fn set_enabled(enabled: bool) -> Result<()> {
    let file = path()?;
    if !enabled {
        return match fs::remove_file(&file) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e).with_context(|| format!("remove {}", file.display())),
        };
    }
    let text = entry(&env::current_exe()?)?;
    write_entry(&file, &text).with_context(|| format!("register {}", file.display()))
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn write_entry(file: &Path, contents: &str) -> std::io::Result<()> {
    fs::create_dir_all(file.parent().unwrap())?;
    let tmp = file.with_extension(format!("{}.tmp", std::process::id()));
    let mut out = fs::File::create_new(&tmp)?;
    let result = out
        .write_all(contents.as_bytes())
        .and_then(|_| fs::rename(&tmp, file));
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::{os::windows::ffi::OsStrExt, ptr::null_mut};

    const HKCU: isize = 0x8000_0001u32 as i32 as isize;
    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const REG_SZ: u32 = 1;
    const RRF_RT_REG_SZ: u32 = 2;
    const ERROR_FILE_NOT_FOUND: i32 = 2;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegGetValueW(
            key: isize,
            subkey: *const u16,
            name: *const u16,
            flags: u32,
            kind: *mut u32,
            data: *mut u8,
            bytes: *mut u32,
        ) -> i32;
        fn RegSetKeyValueW(
            key: isize,
            subkey: *const u16,
            name: *const u16,
            kind: u32,
            data: *const u8,
            bytes: u32,
        ) -> i32;
        fn RegDeleteKeyValueW(key: isize, subkey: *const u16, name: *const u16) -> i32;
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    pub fn enabled() -> Result<bool> {
        // SAFETY: NUL-terminated names live through the call. Query presence only.
        let status = unsafe {
            RegGetValueW(
                HKCU,
                wide(RUN).as_ptr(),
                wide(PRODUCT).as_ptr(),
                RRF_RT_REG_SZ,
                null_mut(),
                null_mut(),
                null_mut(),
            )
        };
        match status {
            0 => Ok(true),
            ERROR_FILE_NOT_FOUND => Ok(false),
            _ => Err(std::io::Error::from_raw_os_error(status).into()),
        }
    }

    pub fn set_enabled(enabled: bool) -> Result<()> {
        let (key, name) = (wide(RUN), wide(PRODUCT));
        let status = if enabled {
            let exe = env::current_exe()?;
            let quote = u16::from(b'"');
            let command: Vec<u16> = [quote]
                .into_iter()
                .chain(exe.as_os_str().encode_wide())
                .chain([quote, 0])
                .collect();
            // SAFETY: All three strings are NUL-terminated. Include the terminator in the byte count.
            unsafe {
                RegSetKeyValueW(
                    HKCU,
                    key.as_ptr(),
                    name.as_ptr(),
                    REG_SZ,
                    command.as_ptr().cast(),
                    std::mem::size_of_val(&command[..]) as u32,
                )
            }
        } else {
            // SAFETY: This removes only our named value, keeping the shared Run key.
            unsafe { RegDeleteKeyValueW(HKCU, key.as_ptr(), name.as_ptr()) }
        };
        if status == 0 || (!enabled && status == ERROR_FILE_NOT_FOUND) {
            Ok(())
        } else {
            Err(std::io::Error::from_raw_os_error(status).into())
        }
    }
}

#[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn launch_agent_escapes_the_executable_as_one_argument() {
        let text = entry(Path::new("/tmp/Migu & <friend>")).unwrap();
        assert!(text.contains("<array><string>/tmp/Migu &amp; &lt;friend&gt;</string></array>"));
        assert!(text.contains("<key>RunAtLoad</key><true/>"));
    }

    #[test]
    fn desktop_entry_escapes_both_layers_like_the_installer() {
        let text = desktop_entry(Path::new(r#"/tmp/100% "$cash"\bin"#)).unwrap();
        assert!(
            text.contains(r#"Exec="/tmp/100%% \\"\\$cash\\"\\\\bin""#),
            "{text}"
        );
        for path in ["/tmp/migu\nExec=other", "/tmp/dir\r/path", "/tmp/foo=bar"] {
            assert!(desktop_entry(Path::new(path)).is_err());
        }
    }
}
