use std::{io, path::Path};

pub fn update(home: &Path, register: bool) -> io::Result<()> {
    #[cfg(windows)]
    {
        use crate::profile::{self, Settings};
        use windows_sys::Win32::{
            Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS},
            System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegDeleteKeyValueW, RegSetKeyValueW},
        };

        let home = profile::absolute(home)?;
        let path = home
            .to_str()
            .ok_or_else(|| io::Error::other("Invalid profile path"))?;
        let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Run");
        let name = wide(&value_name(path));
        let status = if register {
            Settings::read(&home, true)?;
            let exe = std::env::current_exe()?;
            let exe = exe
                .to_str()
                .ok_or_else(|| io::Error::other("Invalid Core executable path"))?;
            let data = wide(&command_line(exe, path)?);
            // SAFETY: key, name and data are NUL-terminated UTF-16 buffers.
            unsafe {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    key.as_ptr(),
                    name.as_ptr(),
                    REG_SZ,
                    data.as_ptr().cast(),
                    (data.len() * size_of::<u16>()) as u32,
                )
            }
        } else {
            // SAFETY: key and name are NUL-terminated UTF-16 buffers.
            let status =
                unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) };
            if matches!(status, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) {
                return Ok(());
            }
            status
        };
        if status != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(status as i32));
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (home, register);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Autostart is supported on Windows",
        ))
    }
}

#[cfg(windows)]
fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain([0]).collect()
}

#[cfg(any(windows, test))]
fn value_name(home: &str) -> String {
    use sha2::{Digest, Sha256};
    format!("TTJCore-{:x}", Sha256::digest(home.as_bytes()))
}

#[cfg(any(windows, test))]
fn command_line(exe: &str, home: &str) -> io::Result<String> {
    let trailing_slashes = home.bytes().rev().take_while(|&byte| byte == b'\\').count();
    let escaping = "\\".repeat(trailing_slashes);
    let line = format!("\"{exe}\" --home \"{home}{escaping}\" ensure --saved");
    if line.encode_utf16().count() > 260 {
        return Err(io::Error::other(
            "Profile and executable paths exceed the Windows autostart command limit",
        ));
    }
    Ok(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autostart_targets_only_the_selected_profile_and_requires_saved_settings() {
        let exe = r"X:\TTJ Core\ttjcore.exe";
        let first = r"X:\TTJ Core\profiles\first";
        let second = r"X:\TTJ Core\profiles\second";
        assert_ne!(value_name(first), value_name(second));
        assert_eq!(
            command_line(exe, first).unwrap(),
            format!("\"{exe}\" --home \"{first}\" ensure --saved")
        );
        assert_eq!(
            command_line(exe, "X:\\").unwrap(),
            format!("\"{exe}\" --home \"X:\\\\\" ensure --saved")
        );
        assert!(command_line(exe, &"x".repeat(260)).is_err());
    }
}
