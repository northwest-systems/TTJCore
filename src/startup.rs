use crate::{
    PROTOCOL_VERSION, ipc,
    profile::{self, Settings},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use std::{
    io,
    path::Path,
    process::{Command, Stdio},
    time::Duration,
};

async fn ready(home: &Path, expected: [u8; 32], saved: bool) -> io::Result<bool> {
    match ipc::running_settings(home).await {
        None => Ok(false),
        Some((version, _)) if version != PROTOCOL_VERSION => Err(io::Error::other(
            "The running Core uses an older protocol; stop it before running ensure",
        )),
        Some((_, Some(active))) if active == expected => Ok(true),
        Some((_, None)) if !saved => Ok(true),
        Some(_) => Err(io::Error::other(
            "The running Core uses different or unknown settings; stop it before running ensure",
        )),
    }
}

struct StartupLock(std::path::PathBuf);
impl Drop for StartupLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

const AUTOSTART_HOLD_FILE: &str = "no-autostart";

fn check_autostart_allowed(home: &Path) -> io::Result<()> {
    if std::env::var("TTJCORE_NO_AUTOSTART")
        .ok()
        .is_some_and(|value| {
            let trimmed = value.trim();
            trimmed == "1" || trimmed.eq_ignore_ascii_case("true")
        })
    {
        return Err(io::Error::other(
            "Core auto-start is disabled by TTJCORE_NO_AUTOSTART",
        ));
    }
    let hold_path = home.join(AUTOSTART_HOLD_FILE);
    if hold_path.exists() {
        return Err(io::Error::other(format!(
            "Core auto-start is disabled for this profile (remove {} to re-enable)",
            hold_path.display()
        )));
    }
    Ok(())
}

pub async fn migrate(home: &Path) -> std::result::Result<(bool, bool), String> {
    ipc::prepare_home(home).map_err(|error| error.to_string())?;
    let home = profile::absolute(home).map_err(|error| error.to_string())?;
    let settings = Settings::read(&home, false).map_err(|error| error.to_string())?;
    let lock_path = home.join("startup.lock");
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&lock_path)
        .map_err(|error| format!("Cannot lock Core profile for migration: {error}"))?;
    let _lock = StartupLock(lock_path);
    let was_running = ipc::running_settings(&home).await.is_some();
    if !was_running && ipc::has_listener(&home).await {
        return Err("Stop the Core using its installed version before running migrate".into());
    }
    let store = crate::store::Store::open(&settings.database_url, true, true)
        .await
        .map_err(|error| error.message)?;
    let outcome = async {
        let (transaction, migrated) = crate::migration::prepare(&store.db)
            .await
            .map_err(|error| error.message)?;
        if was_running && let Err(error) = ipc::stop(&home).await {
            let _ = transaction.rollback().await;
            return Err(error.to_string());
        }
        transaction
            .commit()
            .await
            .map_err(|error| error.to_string())?;
        if migrated {
            crate::migration::ensure_read_indexes(&store.db)
                .await
                .map_err(|error| error.message)?;
        }
        Ok((migrated, was_running))
    }
    .await;
    let _ = store.db.close().await;
    outcome
}

#[cfg(windows)]
fn uninherit_launcher_stdio() -> io::Result<()> {
    use std::ffi::c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetStdHandle(kind: u32) -> *mut c_void;
        fn SetHandleInformation(handle: *mut c_void, mask: u32, flags: u32) -> i32;
    }
    // CREATE_NO_WINDOW still inherits the launcher's original pipe handles.
    // Keeping those handles in the daemon prevents callers from receiving EOF.
    for kind in [-10i32, -11, -12] {
        // SAFETY: these are the documented standard-handle selectors; invalid
        // handles are excluded before calling SetHandleInformation.
        let handle = unsafe { GetStdHandle(kind as u32) };
        if !handle.is_null()
            && handle as isize != -1
            && unsafe { SetHandleInformation(handle, 1, 0) } == 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

/// Starts the shared service only when this profile has no running Core.
pub async fn ensure(home: &Path) -> io::Result<()> {
    ensure_profile(home, false).await
}

pub async fn ensure_profile(home: &Path, require_saved: bool) -> io::Result<()> {
    ipc::prepare_home(home)?;
    let home = profile::absolute(home)?;
    let home = home.as_path();
    check_autostart_allowed(home)?;
    let settings = Settings::read(home, require_saved)?;
    let expected = settings.fingerprint();
    let saved = settings.saved;
    if ready(home, expected, saved).await? {
        return Ok(());
    }
    let lock_path = home.join("startup.lock");
    let mut guard = None;
    for _ in 0..100 {
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&lock_path)
        {
            Ok(_) => {
                guard = Some(StartupLock(lock_path.clone()));
                break;
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                if ready(home, expected, saved).await? {
                    return Ok(());
                }
                if std::fs::metadata(&lock_path)
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.elapsed().ok())
                    .is_some_and(|age| age > Duration::from_secs(60))
                {
                    let _ = std::fs::remove_file(&lock_path);
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            Err(error) => return Err(error),
        }
    }
    let _guard = guard.ok_or_else(|| io::Error::other("Core startup is busy; try again"))?;
    if ready(home, expected, saved).await? {
        return Ok(());
    }
    settings.connect(true).await.map_err(|_| {
        io::Error::other("Cannot initialize Core database; check database settings")
    })?;
    let mut command = Command::new(std::env::current_exe()?);
    command.arg("--home").arg(home).arg("serve");
    if require_saved {
        command.arg("--saved");
    }
    command
        .env("TTJCORE_STARTUP_FINGERPRINT", STANDARD.encode(expected))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        uninherit_launcher_stdio()?;
        command.creation_flags(0x08000000);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command.spawn()?;
    for _ in 0..100 {
        if ready(home, expected, saved).await? {
            return Ok(());
        }
        if child.try_wait()?.is_some() {
            return Err(io::Error::other(
                "Core could not start; run serve to inspect configuration",
            ));
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    Err(io::Error::other("Core startup timed out"))
}

pub async fn run_foreground(home: &Path, initialize: bool, require_saved: bool) -> io::Result<()> {
    ipc::prepare_home(home)?;
    let home = profile::absolute(home)?;
    let settings = Settings::read(&home, require_saved)?;
    let fingerprint = settings.fingerprint();
    if !initialize
        && let Some(expected) = std::env::var_os("TTJCORE_STARTUP_FINGERPRINT")
        && expected != STANDARD.encode(fingerprint).as_str()
    {
        return Err(io::Error::other(
            "Core settings changed during startup; retry ensure",
        ));
    }
    if !initialize && ipc::running_settings(&home).await.is_some() {
        return Err(io::Error::other("Core is already running for this profile"));
    }
    let store = settings
        .connect(initialize)
        .await
        .map_err(|error| io::Error::other(error.message))?;
    if initialize {
        return Ok(());
    }
    ipc::serve_with_settings(std::sync::Arc::new(store), home, Some(fingerprint)).await
}
