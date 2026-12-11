//! One running copy per user.
//!
//! * Windows: a named mutex in the session namespace,
//!   `Local\org.logagent.community.single-instance`.
//! * macOS/Linux: an exclusive `flock` on `instance.lock` in the edition's
//!   own data directory.
//!
//! A second launch exits right away. The guard must stay alive for the
//! whole run of the process.

pub const MUTEX_NAME: &str = r"Local\org.logagent.community.single-instance";

pub struct InstanceGuard {
    #[cfg(target_os = "windows")]
    _handle: windows::Win32::Foundation::HANDLE,
    #[cfg(unix)]
    _file: std::fs::File,
}

// The guard only holds an OS handle that is never used concurrently.
unsafe impl Send for InstanceGuard {}
unsafe impl Sync for InstanceGuard {}

/// `Ok(None)` when another instance already runs.
#[cfg(target_os = "windows")]
pub fn acquire(_lock_file: &std::path::Path) -> std::io::Result<Option<InstanceGuard>> {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;
    let name = HSTRING::from(MUTEX_NAME);
    let handle = unsafe { CreateMutexW(None, true, &name) }
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        let _ = unsafe { CloseHandle(handle) };
        return Ok(None);
    }
    Ok(Some(InstanceGuard { _handle: handle }))
}

#[cfg(unix)]
pub fn acquire(lock_file: &std::path::Path) -> std::io::Result<Option<InstanceGuard>> {
    use std::os::unix::io::AsRawFd;
    if let Some(parent) = lock_file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(lock_file)?;
    let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
    if rc != 0 {
        let err = std::io::Error::last_os_error();
        if err.raw_os_error() == Some(libc::EWOULDBLOCK) {
            return Ok(None);
        }
        return Err(err);
    }
    Ok(Some(InstanceGuard { _file: file }))
}

#[cfg(test)]
mod tests {
    #[test]
    fn mutex_name_is_edition_specific() {
        assert_eq!(
            super::MUTEX_NAME,
            "Local\\org.logagent.community.single-instance"
        );
        assert_eq!(super::MUTEX_NAME.as_bytes()[5], b'\\');
    }
}
