//! Child processes that never outlive the server.

use std::ffi::OsStr;
use std::io;
use std::process::Stdio;
use std::time::Duration;

use tokio::process::{Child, Command};

/// Killed when the handle drops, and by the kernel if the server dies by
/// `kill -9`, so no Soloist is left holding the data dir.
pub fn command(program: impl AsRef<OsStr>) -> Command {
    let mut command = Command::new(program);
    command
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .process_group(0);
    let parent = libc::pid_t::try_from(std::process::id()).unwrap_or(-1);
    // SAFETY: the closure runs between fork and exec and only calls prctl
    // and getppid, which are async-signal-safe and allocate nothing.
    unsafe {
        command.pre_exec(move || {
            let signal = libc::c_ulong::from(libc::SIGKILL.unsigned_abs());
            if libc::prctl(libc::PR_SET_PDEATHSIG, signal) == -1 {
                return Err(io::Error::last_os_error());
            }
            if libc::getppid() != parent {
                return Err(io::Error::from_raw_os_error(libc::ESRCH));
            }
            Ok(())
        });
    }
    command
}

/// SIGINT, then SIGKILL if the child is still there after `patience`.
pub async fn interrupt(child: Option<&mut Child>, patience: Duration) {
    let Some(child) = child else { return };
    if let Some(pid) = child.id().and_then(|pid| libc::pid_t::try_from(pid).ok()) {
        // SAFETY: `pid` is a child this process has not yet reaped, so it
        // cannot name another process.
        unsafe { libc::kill(pid, libc::SIGINT) };
    }
    if tokio::time::timeout(patience, child.wait()).await.is_err() {
        let _ = child.kill().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn interrupt_ends_a_child_that_obeys_sigint() {
        let mut child = command("sleep").arg("60").spawn().unwrap();
        interrupt(Some(&mut child), Duration::from_secs(5)).await;
        let status = child.try_wait().unwrap().expect("reaped");
        assert!(!status.success());
    }

    #[tokio::test]
    async fn interrupt_kills_a_child_that_ignores_sigint() {
        let mut child = command("sh")
            .args(["-c", "trap '' INT; while :; do sleep 0.1; done"])
            .spawn()
            .unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;
        let begun = std::time::Instant::now();
        interrupt(Some(&mut child), Duration::from_millis(300)).await;
        assert!(child.try_wait().unwrap().is_some());
        assert!(begun.elapsed() < Duration::from_secs(3));
    }
}
