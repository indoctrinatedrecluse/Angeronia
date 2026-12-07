#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::Deserialize;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::WindowBuilder;
use wry::WebViewBuilder;

const PAYLOAD_MAGIC: &[u8; 14] = b"ANG_PAYLOAD_V1";

#[derive(Debug)]
enum UserEvent {
    Minimize,
    Drag,
    Progress(u8, String),
    Finished(Result<String, String>),
}

#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
enum SetupIpc {
    Close,
    Minimize,
    Drag,
    Install {
        install_dir: String,
        desktop_shortcut: bool,
        start_menu: bool,
        launch_after: bool,
    },
}

fn default_install_dir() -> String {
    #[cfg(target_os = "windows")]
    {
        if let Some(dir) = read_registry_install_dir() {
            return dir;
        }
        let local = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| "C:\\Users\\Public".into());
        format!("{local}\\Programs\\Angeronia")
    }
    #[cfg(not(target_os = "windows"))]
    {
        "/opt/angeronia".to_string()
    }
}

#[cfg(target_os = "windows")]
fn read_registry_install_dir() -> Option<String> {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = hkcu.open_subkey("Software\\Angeronia").ok()?;
    key.get_value::<String, _>("InstallDir")
        .ok()
        .filter(|s| !s.trim().is_empty())
}

#[cfg(target_os = "windows")]
fn write_registry_install_dir(dir: &str) {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok((key, _)) = hkcu.create_subkey("Software\\Angeronia") {
        let _ = key.set_value("InstallDir", &dir);
    }
}

#[cfg(target_os = "windows")]
fn register_uninstall_entry(dest: &Path, uninstaller_path: &Path) {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    let size_kb: u32 = fs::read_dir(dest)
        .ok()
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| e.metadata().ok())
                .map(|m| m.len() / 1024)
                .sum::<u64>() as u32
        })
        .unwrap_or(20_000);

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok((key, _)) =
        hkcu.create_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Angeronia")
    {
        let exe = dest.join("angeronia.exe");
        let _ = key.set_value("DisplayName", &"Angeronia IDE");
        let _ = key.set_value("DisplayVersion", &env!("CARGO_PKG_VERSION"));
        let _ = key.set_value("Publisher", &"Abhishek Mitra (indoctrinatedrecluse)");
        let _ = key.set_value("DisplayIcon", &format!("{},0", exe.to_string_lossy()));
        let _ = key.set_value("InstallLocation", &dest.to_string_lossy().to_string());
        let _ = key.set_value(
            "URLInfoAbout",
            &"https://github.com/indoctrinatedrecluse/Angeronia",
        );
        let _ = key.set_value(
            "UninstallString",
            &format!("\"{}\" --uninstall", uninstaller_path.to_string_lossy()),
        );
        let _ = key.set_value(
            "QuietUninstallString",
            &format!(
                "\"{}\" --uninstall --quiet",
                uninstaller_path.to_string_lossy()
            ),
        );
        let _ = key.set_value("NoModify", &1u32);
        let _ = key.set_value("NoRepair", &1u32);
        let _ = key.set_value("EstimatedSize", &size_kb);
    }
}

#[cfg(not(target_os = "windows"))]
fn register_uninstall_entry(_dest: &Path, _uninstaller_path: &Path) {}

fn write_uninstaller_copy(dest_exe: &Path) {
    let Ok(cur) = std::env::current_exe() else {
        return;
    };
    let Ok(mut f) = File::open(&cur) else {
        return;
    };
    let Ok(meta) = f.metadata() else {
        return;
    };
    let file_len = meta.len();
    let footer_len = (PAYLOAD_MAGIC.len() + 8) as u64;
    let mut stub_len = file_len;

    if file_len > footer_len && f.seek(SeekFrom::End(-(footer_len as i64))).is_ok() {
        let mut footer = vec![0u8; footer_len as usize];
        if f.read_exact(&mut footer).is_ok() && &footer[8..] == PAYLOAD_MAGIC {
            let mut len_bytes = [0u8; 8];
            len_bytes.copy_from_slice(&footer[..8]);
            let payload_len = u64::from_le_bytes(len_bytes);
            if payload_len > 0 && payload_len + footer_len <= file_len {
                stub_len = file_len - footer_len - payload_len;
            }
        }
    }

    if f.seek(SeekFrom::Start(0)).is_ok()
        && let Ok(mut out) = File::create(dest_exe)
    {
        let mut remaining = stub_len;
        let mut buf = [0u8; 65536];
        while remaining > 0 {
            let to_read = remaining.min(buf.len() as u64) as usize;
            let Ok(n) = f.read(&mut buf[..to_read]) else {
                break;
            };
            if n == 0 {
                break;
            }
            let _ = out.write_all(&buf[..n]);
            remaining -= n as u64;
        }
    }
}

#[cfg(target_os = "windows")]
fn perform_uninstall(quiet: bool) {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    let _ = run_hidden("taskkill", &["/F", "/IM", "angeronia.exe"]);
    std::thread::sleep(std::time::Duration::from_millis(300));

    let install_dir = read_registry_install_dir();
    let ps_clean = "$d = [Environment]::GetFolderPath('Desktop') + '\\Angeronia.lnk'; $s = [Environment]::GetFolderPath('Programs') + '\\Angeronia.lnk'; Remove-Item -Force -ErrorAction SilentlyContinue $d, $s";
    let _ = run_hidden("powershell", &["-NoProfile", "-Command", ps_clean]);

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let _ = hkcu
        .delete_subkey_all("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Angeronia");
    if let Ok(key) = hkcu.open_subkey_with_flags("Software\\Angeronia", winreg::enums::KEY_WRITE) {
        let _ = key.delete_value("InstallDir");
    }

    if let Some(dir) = install_dir {
        let cmd_str = format!("ping 127.0.0.1 -n 2 >nul & rmdir /s /q \"{}\"", dir);
        let mut cmd = Command::new("cmd");
        cmd.args(["/c", &cmd_str]);
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let _ = cmd.spawn();
    }

    if !quiet {
        let _ = run_hidden(
            "powershell",
            &[
                "-NoProfile",
                "-Command",
                "Add-Type -AssemblyName PresentationFramework; [System.Windows.MessageBox]::Show('Angeronia IDE has been uninstalled. Your license/trial state remains preserved.', 'Angeronia Uninstaller') | Out-Null",
            ],
        );
    }
}

#[cfg(not(target_os = "windows"))]
fn perform_uninstall(_quiet: bool) {}

#[cfg(not(target_os = "windows"))]
fn write_registry_install_dir(_dir: &str) {}

fn extract_embedded_or_sidecar_zip(dest_zip: &Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("current_exe failed: {e}"))?;
    let mut f = File::open(&exe).map_err(|e| format!("open setup exe failed: {e}"))?;
    let file_len = f.metadata().map_err(|e| e.to_string())?.len();
    let footer_len = (PAYLOAD_MAGIC.len() + 8) as u64;

    if file_len > footer_len {
        f.seek(SeekFrom::End(-(footer_len as i64)))
            .map_err(|e| e.to_string())?;
        let mut footer = vec![0u8; footer_len as usize];
        f.read_exact(&mut footer).map_err(|e| e.to_string())?;
        if &footer[8..] == PAYLOAD_MAGIC {
            let mut len_bytes = [0u8; 8];
            len_bytes.copy_from_slice(&footer[..8]);
            let payload_len = u64::from_le_bytes(len_bytes);
            if payload_len > 0 && payload_len + footer_len <= file_len {
                let start = file_len - footer_len - payload_len;
                f.seek(SeekFrom::Start(start)).map_err(|e| e.to_string())?;
                let mut buf = vec![0u8; payload_len as usize];
                f.read_exact(&mut buf).map_err(|e| e.to_string())?;
                let mut out = File::create(dest_zip).map_err(|e| e.to_string())?;
                out.write_all(&buf).map_err(|e| e.to_string())?;
                return Ok(());
            }
        }
    }

    // Fallback: look for Angeronia-portable.zip next to setup exe
    if let Some(parent) = exe.parent() {
        let sidecar = parent.join("Angeronia-portable.zip");
        if sidecar.exists() {
            fs::copy(&sidecar, dest_zip).map_err(|e| e.to_string())?;
            return Ok(());
        }
    }

    Err("Embedded Angeronia payload archive was not found inside this setup binary.".to_string())
}

fn run_hidden(program: &str, args: &[&str]) -> Result<(), String> {
    let mut cmd = Command::new(program);
    cmd.args(args);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = cmd.output().map_err(|e| format!("{program} failed: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!(
            "{program} exited with {}: {}",
            out.status,
            err.trim()
        ));
    }
    Ok(())
}

fn perform_install(
    install_dir: &str,
    desktop_shortcut: bool,
    start_menu: bool,
    launch_after: bool,
    proxy: &tao::event_loop::EventLoopProxy<UserEvent>,
) -> Result<String, String> {
    let dest = PathBuf::from(install_dir.trim());
    if dest.as_os_str().is_empty() {
        return Err("Install directory cannot be empty.".to_string());
    }

    let _ = proxy.send_event(UserEvent::Progress(
        12,
        "Stopping any active Angeronia processes...".into(),
    ));
    #[cfg(target_os = "windows")]
    {
        let _ = run_hidden("taskkill", &["/F", "/IM", "angeronia.exe"]);
        std::thread::sleep(std::time::Duration::from_millis(350));
    }

    let _ = proxy.send_event(UserEvent::Progress(
        30,
        "Preparing installation directory...".into(),
    ));
    fs::create_dir_all(&dest).map_err(|e| format!("Failed to create directory: {e}"))?;

    let tmp_zip =
        std::env::temp_dir().join(format!("angeronia_payload_{}.zip", std::process::id()));
    let _ = proxy.send_event(UserEvent::Progress(
        48,
        "Extracting Angeronia Imperial payload...".into(),
    ));
    extract_embedded_or_sidecar_zip(&tmp_zip)?;

    let dest_str = dest.to_string_lossy().to_string();
    let zip_str = tmp_zip.to_string_lossy().to_string();

    #[cfg(target_os = "windows")]
    {
        let sys_root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
        let tar_exe = format!("{sys_root}\\System32\\tar.exe");
        if run_hidden(&tar_exe, &["-xf", &zip_str, "-C", &dest_str]).is_err() {
            let ps_cmd = format!(
                "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
                zip_str.replace('\'', "''"),
                dest_str.replace('\'', "''")
            );
            run_hidden("powershell", &["-NoProfile", "-Command", &ps_cmd])?;
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        run_hidden("unzip", &["-o", &zip_str, "-d", &dest_str])?;
    }
    let _ = fs::remove_file(&tmp_zip);

    write_registry_install_dir(&dest_str);

    let uninstaller_exe = dest.join("AngeroniaUninstall.exe");
    write_uninstaller_copy(&uninstaller_exe);
    register_uninstall_entry(&dest, &uninstaller_exe);

    let exe_path = dest.join("angeronia.exe");
    #[cfg(target_os = "windows")]
    {
        let _ = proxy.send_event(UserEvent::Progress(
            82,
            "Creating shortcuts & registering Start entry...".into(),
        ));
        let target_exe = exe_path.to_string_lossy().replace('\'', "''");
        let work_dir = dest_str.replace('\'', "''");
        if desktop_shortcut {
            let script = format!(
                "$ws = New-Object -ComObject WScript.Shell; $s = $ws.CreateShortcut([Environment]::GetFolderPath('Desktop') + '\\Angeronia.lnk'); $s.TargetPath = '{target_exe}'; $s.WorkingDirectory = '{work_dir}'; $s.Save()"
            );
            let _ = run_hidden("powershell", &["-NoProfile", "-Command", &script]);
        }
        if start_menu {
            let script = format!(
                "$ws = New-Object -ComObject WScript.Shell; $dir = [Environment]::GetFolderPath('Programs'); $s = $ws.CreateShortcut($dir + '\\Angeronia.lnk'); $s.TargetPath = '{target_exe}'; $s.WorkingDirectory = '{work_dir}'; $s.Save()"
            );
            let _ = run_hidden("powershell", &["-NoProfile", "-Command", &script]);
        }
    }

    let _ = proxy.send_event(UserEvent::Progress(
        100,
        "Angeronia installed successfully!".into(),
    ));
    if launch_after && exe_path.exists() {
        let _ = Command::new(&exe_path).spawn();
    }

    Ok(format!("Installed to {dest_str}"))
}

fn setup_html(default_dir: &str, is_update: bool) -> String {
    let escaped_dir = default_dir.replace('\\', "\\\\").replace('"', "\\\"");
    format!(
        r#"<!DOCTYPE html>
<html>
<head>
<meta charset="utf-8" />
<style>
  * {{ box-sizing: border-box; }}
  body {{
    margin: 0; height: 100vh; overflow: hidden;
    font-family: "Segoe UI", system-ui, sans-serif;
    background: radial-gradient(circle at 20% 15%, rgba(126,34,206,0.28), transparent 48%),
                radial-gradient(circle at 80% 85%, rgba(229,184,75,0.16), transparent 50%),
                #0a0711;
    color: #f3ead8;
    border: 1px solid rgba(229,184,75,0.45);
    display: flex; flex-direction: column;
  }}
  .titlebar {{
    height: 36px; display: flex; align-items: center; justify-content: space-between;
    padding: 0 12px; background: rgba(16,10,28,0.92);
    border-bottom: 1px solid rgba(229,184,75,0.28);
    user-select: none; -webkit-app-region: drag;
  }}
  .brand {{ font-size: 12px; font-weight: 700; letter-spacing: 0.08em; color: #f5d061; }}
  .win-btns {{ display: flex; gap: 6px; -webkit-app-region: no-drag; }}
  .win-btn {{
    width: 24px; height: 22px; border-radius: 5px; border: 1px solid rgba(229,184,75,0.25);
    background: rgba(255,255,255,0.04); color: #f3ead8; cursor: pointer; font-size: 11px;
  }}
  .win-btn:hover {{ background: rgba(229,184,75,0.2); }}
  .main {{ flex: 1; padding: 22px 26px; display: flex; flex-direction: column; gap: 14px; }}
  .numerals {{
    display: flex; justify-content: center; gap: 18px;
    font-family: Georgia, serif; font-size: 16px; letter-spacing: 0.25em;
    color: #e5b84b; text-shadow: 0 0 12px rgba(229,184,75,0.6);
    animation: pulseGlow 3s ease-in-out infinite;
  }}
  @keyframes pulseGlow {{
    0%, 100% {{ opacity: 0.65; transform: scale(1); }}
    50% {{ opacity: 1; transform: scale(1.03); }}
  }}
  h1 {{ margin: 0; font-size: 20px; text-align: center; color: #fde68a; }}
  .sub {{ margin: 0; font-size: 12.5px; text-align: center; color: #b9a9cb; }}
  .card {{
    background: rgba(18,12,30,0.86); border: 1px solid rgba(229,184,75,0.28);
    border-radius: 10px; padding: 14px; display: flex; flex-direction: column; gap: 10px;
  }}
  label {{ font-size: 12px; color: #e2d5f0; display: flex; align-items: center; gap: 8px; cursor: pointer; }}
  input[type=text] {{
    width: 100%; padding: 8px 10px; border-radius: 6px;
    border: 1px solid rgba(229,184,75,0.35); background: #090611; color: #f3ead8;
    font-size: 12.5px; outline: none;
  }}
  .track {{
    width: 100%; height: 10px; border-radius: 999px;
    background: rgba(255,255,255,0.08); border: 1px solid rgba(229,184,75,0.35); overflow: hidden;
  }}
  .fill {{
    height: 100%; width: 0%; background: linear-gradient(90deg, #7e22ce, #e5b84b);
    transition: width 0.25s ease;
  }}
  .actions {{ display: flex; justify-content: flex-end; gap: 10px; margin-top: auto; }}
  .btn {{
    padding: 9px 18px; border-radius: 7px; border: 1px solid rgba(229,184,75,0.45);
    background: rgba(255,255,255,0.06); color: #f3ead8; font-weight: 600; cursor: pointer;
  }}
  .btn.primary {{
    background: linear-gradient(135deg, #7e22ce, #b45309); border-color: #fde68a; color: #fffbeb;
  }}
  .btn:disabled {{ opacity: 0.5; cursor: not-allowed; }}
  .status {{ font-size: 12px; color: #d8c8eb; min-height: 18px; }}
</style>
</head>
<body>
  <div class="titlebar" onmousedown="if(!event.target.closest('button')) post({{cmd:'drag'}})">
    <span class="brand">⚔️ ANGERONIA IMPERIAL SETUP — v0.1.3</span>
    <div class="win-btns">
      <button class="win-btn" onclick="post({{cmd:'minimize'}})">—</button>
      <button class="win-btn" onclick="post({{cmd:'close'}})">✕</button>
    </div>
  </div>
  <div class="main">
    <div class="numerals">I · II · III · IV · V</div>
    <h1>{title}</h1>
    <p class="sub">Silentium et Ferrum — The Imperial Rust &amp; Polyglot Sanctum</p>

    <div class="card">
      <div style="font-size:12px;color:#f5d061;font-weight:600;">Install Directory</div>
      <input type="text" id="dir" value="{escaped_dir}" />
      <label><input type="checkbox" id="desktop" checked /> Create Desktop Shortcut</label>
      <label><input type="checkbox" id="startmenu" checked /> Pin to Start Menu</label>
      <label><input type="checkbox" id="launch" checked /> Launch Angeronia after install</label>
    </div>

    <div class="track"><div class="fill" id="fill"></div></div>
    <div class="status" id="status">Ready to forge installation.</div>

    <div class="actions">
      <button class="btn" id="cancelBtn" onclick="post({{cmd:'close'}})">Cancel</button>
      <button class="btn primary" id="installBtn" onclick="startInstall()">Install Angeronia</button>
    </div>
  </div>

<script>
  function post(obj) {{ window.ipc.postMessage(JSON.stringify(obj)); }}
  function startInstall() {{
    document.getElementById('installBtn').disabled = true;
    post({{
      cmd: 'install',
      install_dir: document.getElementById('dir').value,
      desktop_shortcut: document.getElementById('desktop').checked,
      start_menu: document.getElementById('startmenu').checked,
      launch_after: document.getElementById('launch').checked,
    }});
  }}
  window.__setupProgress = function(pct, msg) {{
    document.getElementById('fill').style.width = pct + '%';
    document.getElementById('status').textContent = msg;
  }};
  window.__setupDone = function(ok, msg) {{
    document.getElementById('status').textContent = msg;
    if (ok) {{
      document.getElementById('cancelBtn').textContent = 'Close';
    }} else {{
      document.getElementById('installBtn').disabled = false;
    }}
  }};
  {auto_update_js}
</script>
</body>
</html>"#,
        title = if is_update {
            "Upgrading Angeronia Sanctum"
        } else {
            "Install Angeronia IDE"
        },
        auto_update_js = if is_update {
            "window.addEventListener('DOMContentLoaded', () => setTimeout(startInstall, 350));"
        } else {
            ""
        }
    )
}

fn main() {
    if std::env::args().any(|a| a == "--uninstall") {
        let quiet = std::env::args().any(|a| a == "--quiet");
        perform_uninstall(quiet);
        return;
    }
    let is_update = std::env::args().any(|a| a == "--update");
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let window = WindowBuilder::new()
        .with_title("Angeronia Setup")
        .with_decorations(false)
        .with_inner_size(tao::dpi::LogicalSize::new(560.0, 440.0))
        .with_resizable(false)
        .build(&event_loop)
        .expect("Failed to create setup window");

    let html = setup_html(&default_install_dir(), is_update);

    let ipc_proxy = proxy.clone();
    let webview = WebViewBuilder::new()
        .with_html(html)
        .with_ipc_handler(move |req| {
            let Ok(msg) = serde_json::from_str::<SetupIpc>(req.body()) else {
                return;
            };
            match msg {
                SetupIpc::Close => std::process::exit(0),
                SetupIpc::Minimize => {
                    let _ = ipc_proxy.send_event(UserEvent::Minimize);
                }
                SetupIpc::Drag => {
                    let _ = ipc_proxy.send_event(UserEvent::Drag);
                }
                SetupIpc::Install {
                    install_dir,
                    desktop_shortcut,
                    start_menu,
                    launch_after,
                } => {
                    let p = ipc_proxy.clone();
                    std::thread::spawn(move || {
                        let res = perform_install(
                            &install_dir,
                            desktop_shortcut,
                            start_menu,
                            launch_after,
                            &p,
                        );
                        let _ = p.send_event(UserEvent::Finished(res));
                    });
                }
            }
        })
        .build(&window)
        .expect("Failed to build setup WebView");

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => *control_flow = ControlFlow::Exit,
            Event::UserEvent(UserEvent::Minimize) => {
                window.set_minimized(true);
            }
            Event::UserEvent(UserEvent::Drag) => {
                let _ = window.drag_window();
            }
            Event::UserEvent(UserEvent::Progress(pct, msg)) => {
                let js = format!(
                    "window.__setupProgress({}, {});",
                    pct,
                    serde_json::to_string(&msg).unwrap_or_else(|_| "\"\"".into())
                );
                let _ = webview.evaluate_script(&js);
            }
            Event::UserEvent(UserEvent::Finished(res)) => {
                let (ok, msg) = match res {
                    Ok(m) => (true, m),
                    Err(e) => (false, e),
                };
                let js = format!(
                    "window.__setupDone({}, {});",
                    ok,
                    serde_json::to_string(&msg).unwrap_or_else(|_| "\"\"".into())
                );
                let _ = webview.evaluate_script(&js);
            }
            _ => {}
        }
    });
}
