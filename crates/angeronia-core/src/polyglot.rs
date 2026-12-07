use crate::logging::truncate_bounded;
use serde::Serialize;
use std::path::Path;
use std::time::{Duration, Instant};
use tokio::process::Command;

const MAX_POLYGLOT_OUT: usize = 24_576;

#[derive(Debug, Clone, Serialize)]
pub struct PolyglotRunReport {
    pub language: String,
    pub command_line: String,
    pub available: bool,
    pub success: bool,
    pub exit_code: i32,
    pub duration_ms: u128,
    pub output: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct LspServerSpec {
    pub language: String,
    pub command: String,
    pub args: Vec<String>,
}

/// Returns the recommended stdio LSP server for a given file path.
pub fn detect_lsp_for_file(file_path: &Path) -> Option<LspServerSpec> {
    let ext = file_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())?;
    match ext.as_str() {
        "rs" => Some(LspServerSpec {
            language: "Rust".to_string(),
            command: "rust-analyzer".to_string(),
            args: vec![],
        }),
        "zig" => Some(LspServerSpec {
            language: "Zig".to_string(),
            command: "zls".to_string(),
            args: vec![],
        }),
        "go" => Some(LspServerSpec {
            language: "Go".to_string(),
            command: "gopls".to_string(),
            args: vec![],
        }),
        "c" | "h" | "cpp" | "hpp" | "cc" | "cxx" => Some(LspServerSpec {
            language: "C/C++".to_string(),
            command: "clangd".to_string(),
            args: vec![],
        }),
        "py" | "pyi" => Some(LspServerSpec {
            language: "Python".to_string(),
            command: "pyright-langserver".to_string(),
            args: vec!["--stdio".to_string()],
        }),
        "ts" | "tsx" | "js" | "jsx" | "mjs" => Some(LspServerSpec {
            language: "TypeScript/JavaScript".to_string(),
            command: "typescript-language-server".to_string(),
            args: vec!["--stdio".to_string()],
        }),
        _ => None,
    }
}

/// Compiles and/or executes an active source file using its detected language toolchain.
pub async fn run_polyglot_file(
    file_path: &Path,
    workspace_root: Option<&Path>,
) -> PolyglotRunReport {
    let ext = file_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    let cwd = workspace_root
        .filter(|p| p.is_dir())
        .or_else(|| file_path.parent())
        .unwrap_or_else(|| Path::new("."));
    let file_str = file_path.to_string_lossy().to_string();

    let started = Instant::now();

    // C / C++ / Rust single-file compile + execute via temp binary
    if matches!(
        ext.as_str(),
        "c" | "cpp" | "cc" | "cxx" | "rs" | "f90" | "f95" | "f03"
    ) {
        let bin_name = format!(
            "angeronia_poly_{}{}",
            std::process::id(),
            if cfg!(windows) { ".exe" } else { "" }
        );
        let bin_path = std::env::temp_dir().join(bin_name);
        let bin_str = bin_path.to_string_lossy().to_string();

        let (lang, compiler, compile_args): (&str, &str, Vec<&str>) = match ext.as_str() {
            "c" => ("C", "gcc", vec![&file_str, "-O2", "-o", &bin_str]),
            "cpp" | "cc" | "cxx" => (
                "C++",
                "g++",
                vec![&file_str, "-std=c++20", "-O2", "-o", &bin_str],
            ),
            "rs" => (
                "Rust",
                "rustc",
                vec!["--edition", "2024", &file_str, "-o", &bin_str],
            ),
            _ => ("Fortran", "gfortran", vec![&file_str, "-o", &bin_str]),
        };

        let comp_fut = Command::new(compiler)
            .args(&compile_args)
            .current_dir(cwd)
            .output();
        match tokio::time::timeout(Duration::from_secs(30), comp_fut).await {
            Ok(Ok(out)) if out.status.success() => {
                let run_fut = Command::new(&bin_path).current_dir(cwd).output();
                let res = tokio::time::timeout(Duration::from_secs(30), run_fut).await;
                let _ = std::fs::remove_file(&bin_path);
                return finish_cmd_result(
                    lang,
                    &format!(
                        "{compiler} {} && run",
                        file_path.file_name().and_then(|n| n.to_str()).unwrap_or("")
                    ),
                    res,
                    started,
                );
            }
            Ok(Ok(out)) => {
                let _ = std::fs::remove_file(&bin_path);
                let combined = format!(
                    "{}\n{}",
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr)
                )
                .trim()
                .to_string();
                return PolyglotRunReport {
                    language: lang.to_string(),
                    command_line: format!("{compiler} {}", compile_args.join(" ")),
                    available: true,
                    success: false,
                    exit_code: out.status.code().unwrap_or(1),
                    duration_ms: started.elapsed().as_millis(),
                    output: truncate_bounded(&combined, MAX_POLYGLOT_OUT),
                };
            }
            Ok(Err(e)) => {
                return PolyglotRunReport {
                    language: lang.to_string(),
                    command_line: compiler.to_string(),
                    available: false,
                    success: false,
                    exit_code: -1,
                    duration_ms: started.elapsed().as_millis(),
                    output: format!("{compiler} not found or failed to launch: {e}"),
                };
            }
            Err(_) => {
                return PolyglotRunReport {
                    language: lang.to_string(),
                    command_line: compiler.to_string(),
                    available: true,
                    success: false,
                    exit_code: -1,
                    duration_ms: started.elapsed().as_millis(),
                    output: format!("{compiler} compilation timed out after 30s."),
                };
            }
        }
    }

    let (lang, prog, args): (&str, &str, Vec<&str>) = match ext.as_str() {
        "py" => ("Python", "python", vec![&file_str]),
        "go" => ("Go", "go", vec!["run", &file_str]),
        "zig" => ("Zig", "zig", vec!["run", &file_str]),
        "js" | "mjs" => ("JavaScript", "node", vec![&file_str]),
        "ts" | "tsx" => (
            "TypeScript",
            if cfg!(windows) { "npx.cmd" } else { "npx" },
            vec!["--yes", "tsx", &file_str],
        ),
        "lua" => ("Lua", "lua", vec![&file_str]),
        "hs" => ("Haskell", "runghc", vec![&file_str]),
        "ex" | "exs" => ("Elixir", "elixir", vec![&file_str]),
        "nim" => ("Nim", "nim", vec!["c", "-r", "--hints:off", &file_str]),
        "pl" => ("Perl", "perl", vec![&file_str]),
        "sh" => ("Shell", "bash", vec![&file_str]),
        "ps1" => (
            "PowerShell",
            "powershell",
            vec![
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                &file_str,
            ],
        ),
        _ => {
            return PolyglotRunReport {
                language: ext.to_uppercase(),
                command_line: String::new(),
                available: false,
                success: false,
                exit_code: -1,
                duration_ms: started.elapsed().as_millis(),
                output: format!("No built-in runner configured for '.{ext}' files."),
            };
        }
    };

    let fut = Command::new(prog).args(&args).current_dir(cwd).output();
    let res = tokio::time::timeout(Duration::from_secs(30), fut).await;
    finish_cmd_result(lang, &format!("{prog} {}", args.join(" ")), res, started)
}

fn finish_cmd_result(
    lang: &str,
    cmd_line: &str,
    res: Result<Result<std::process::Output, std::io::Error>, tokio::time::error::Elapsed>,
    started: Instant,
) -> PolyglotRunReport {
    match res {
        Ok(Ok(out)) => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            let combined = format!("{stdout}\n{stderr}").trim().to_string();
            PolyglotRunReport {
                language: lang.to_string(),
                command_line: cmd_line.to_string(),
                available: true,
                success: out.status.success(),
                exit_code: out
                    .status
                    .code()
                    .unwrap_or(if out.status.success() { 0 } else { 1 }),
                duration_ms: started.elapsed().as_millis(),
                output: truncate_bounded(
                    if combined.is_empty() {
                        "(process exited with no output)"
                    } else {
                        &combined
                    },
                    MAX_POLYGLOT_OUT,
                ),
            }
        }
        Ok(Err(e)) => PolyglotRunReport {
            language: lang.to_string(),
            command_line: cmd_line.to_string(),
            available: false,
            success: false,
            exit_code: -1,
            duration_ms: started.elapsed().as_millis(),
            output: format!("Failed to launch '{cmd_line}': {e}"),
        },
        Err(_) => PolyglotRunReport {
            language: lang.to_string(),
            command_line: cmd_line.to_string(),
            available: true,
            success: false,
            exit_code: -1,
            duration_ms: started.elapsed().as_millis(),
            output: "Execution timed out after 30s.".to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_extensions_to_lsp_servers() {
        assert_eq!(
            detect_lsp_for_file(Path::new("main.rs")).unwrap().command,
            "rust-analyzer"
        );
        assert_eq!(
            detect_lsp_for_file(Path::new("app.zig")).unwrap().command,
            "zls"
        );
        assert_eq!(
            detect_lsp_for_file(Path::new("main.go")).unwrap().command,
            "gopls"
        );
        assert_eq!(
            detect_lsp_for_file(Path::new("main.py")).unwrap().command,
            "pyright-langserver"
        );
    }
}
