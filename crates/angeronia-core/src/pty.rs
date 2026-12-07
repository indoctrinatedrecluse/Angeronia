use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};

/// Holds active interactive PTY sessions for The Forge terminal deck.
pub struct PtyManager {
    sessions: Arc<Mutex<HashMap<String, ActivePty>>>,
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
            sessions: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Spawns the default `"main"` PTY session in `cwd`.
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
        self.spawn_session("main", cwd, None, cols, rows, on_data, on_exit)
    }

    /// Spawns a named PTY session with an optional profile (`"powershell"`, `"cmd"`, `"git-bash"`, `"wsl"`, `"bash"`, `"zsh"`).
    #[allow(clippy::too_many_arguments)]
    pub fn spawn_session<F, E>(
        &self,
        session_id: &str,
        cwd: &Path,
        profile: Option<&str>,
        cols: u16,
        rows: u16,
        on_data: F,
        on_exit: E,
    ) -> Result<(), String>
    where
        F: Fn(Vec<u8>) + Send + 'static,
        E: Fn() + Send + 'static,
    {
        self.kill_session(session_id);

        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows: rows.max(4),
                cols: cols.max(20),
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| format!("Failed to open PTY: {e}"))?;

        let (shell, extra_args) = resolve_shell_profile(profile);
        let mut cmd = CommandBuilder::new(shell);
        for arg in extra_args {
            cmd.arg(arg);
        }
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
            let mut guard = self.sessions.lock().map_err(|_| "PTY lock poisoned")?;
            guard.insert(
                session_id.to_string(),
                ActivePty {
                    master: pair.master,
                    writer,
                    child,
                },
            );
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

    pub fn write(&self, data: &[u8]) -> Result<(), String> {
        self.write_session("main", data)
    }

    pub fn write_session(&self, session_id: &str, data: &[u8]) -> Result<(), String> {
        let mut guard = self.sessions.lock().map_err(|_| "PTY lock poisoned")?;
        if let Some(pty) = guard.get_mut(session_id) {
            pty.writer
                .write_all(data)
                .map_err(|e| format!("PTY write failed: {e}"))?;
            pty.writer
                .flush()
                .map_err(|e| format!("PTY flush failed: {e}"))?;
        }
        Ok(())
    }

    pub fn resize(&self, cols: u16, rows: u16) -> Result<(), String> {
        self.resize_session("main", cols, rows)
    }

    pub fn resize_session(&self, session_id: &str, cols: u16, rows: u16) -> Result<(), String> {
        let guard = self.sessions.lock().map_err(|_| "PTY lock poisoned")?;
        if let Some(pty) = guard.get(session_id) {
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

    pub fn kill_session(&self, session_id: &str) {
        if let Ok(mut guard) = self.sessions.lock()
            && let Some(pty) = guard.remove(session_id)
        {
            kill_active_pty(pty);
        }
    }

    /// Terminates all active PTY child processes and their process trees.
    pub fn kill(&self) {
        if let Ok(mut guard) = self.sessions.lock() {
            for (_, pty) in guard.drain() {
                kill_active_pty(pty);
            }
        }
    }
}

fn kill_active_pty(mut pty: ActivePty) {
    #[cfg(windows)]
    if let Some(pid) = pty.child.process_id() {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let _ = std::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
    }
    let _ = pty.child.kill();
}

fn resolve_shell_profile(profile: Option<&str>) -> (String, Vec<String>) {
    match profile.unwrap_or("default") {
        "cmd" if cfg!(windows) => ("cmd.exe".to_string(), vec![]),
        "git-bash" if cfg!(windows) => {
            let candidates = [
                "C:\\Program Files\\Git\\bin\\bash.exe",
                "C:\\Program Files (x86)\\Git\\bin\\bash.exe",
            ];
            for c in candidates {
                if Path::new(c).exists() {
                    return (c.to_string(), vec!["--login".to_string(), "-i".to_string()]);
                }
            }
            ("bash.exe".to_string(), vec![])
        }
        "wsl" if cfg!(windows) => ("wsl.exe".to_string(), vec![]),
        "powershell" if cfg!(windows) => ("powershell.exe".to_string(), vec![]),
        "zsh" => ("zsh".to_string(), vec![]),
        "bash" => ("bash".to_string(), vec![]),
        _ => (default_shell(), vec![]),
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
