use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};

/// Holds the active interactive PTY session for The Forge terminal.
pub struct PtyManager {
    inner: Arc<Mutex<Option<ActivePty>>>,
}

struct ActivePty {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    child: Box<dyn Child + Send + Sync>,
}

impl Default for PtyManager {
    fn default() -> Self {
        Self::new()
    }
}

impl PtyManager {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(None)),
        }
    }

    /// Spawns a new interactive shell PTY in `cwd`, replacing any previous session.
    pub fn spawn<F, E>(
        &self,
        cwd: &Path,
        cols: u16,
        rows: u16,
        on_data: F,
        on_exit: E,
    ) -> Result<(), String>
    where
        F: Fn(Vec<u8>) + Send + 'static,
        E: Fn() + Send + 'static,
    {
        self.kill();

        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows: rows.max(4),
                cols: cols.max(20),
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| format!("Failed to open PTY: {e}"))?;

        let shell = default_shell();
        let mut cmd = CommandBuilder::new(shell);
        cmd.cwd(cwd);
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("LANG", "en_US.UTF-8");

        let child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| format!("Failed to spawn shell: {e}"))?;

        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| format!("Failed to clone PTY reader: {e}"))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|e| format!("Failed to acquire PTY writer: {e}"))?;

        {
            let mut guard = self.inner.lock().map_err(|_| "PTY lock poisoned")?;
            *guard = Some(ActivePty {
                master: pair.master,
                writer,
                child,
            });
        }

        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => on_data(buf[..n].to_vec()),
                }
            }
            on_exit();
        });

        Ok(())
    }

    /// Writes user keystrokes or commands to the active PTY.
    pub fn write(&self, data: &[u8]) -> Result<(), String> {
        let mut guard = self.inner.lock().map_err(|_| "PTY lock poisoned")?;
        if let Some(pty) = guard.as_mut() {
            pty.writer
                .write_all(data)
                .map_err(|e| format!("PTY write failed: {e}"))?;
            pty.writer
                .flush()
                .map_err(|e| format!("PTY flush failed: {e}"))?;
        }
        Ok(())
    }

    /// Resizes the active PTY to match the xterm.js viewport.
    pub fn resize(&self, cols: u16, rows: u16) -> Result<(), String> {
        let guard = self.inner.lock().map_err(|_| "PTY lock poisoned")?;
        if let Some(pty) = guard.as_ref() {
            pty.master
                .resize(PtySize {
                    rows: rows.max(4),
                    cols: cols.max(20),
                    pixel_width: 0,
                    pixel_height: 0,
                })
                .map_err(|e| format!("PTY resize failed: {e}"))?;
        }
        Ok(())
    }

    /// Terminates any active PTY child process and its process tree.
    pub fn kill(&self) {
        if let Ok(mut guard) = self.inner.lock()
            && let Some(mut pty) = guard.take()
        {
            #[cfg(windows)]
            if let Some(pid) = pty.child.process_id() {
                let _ = std::process::Command::new("taskkill")
                    .args(["/PID", &pid.to_string(), "/T", "/F"])
                    .output();
            }
            let _ = pty.child.kill();
        }
    }
}

fn default_shell() -> String {
    #[cfg(windows)]
    {
        "powershell.exe".to_string()
    }
    #[cfg(not(windows))]
    {
        std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".to_string())
    }
}
