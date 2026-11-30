//! `.doc → .docx` through the teacher's own Microsoft Word (ADR-012 — the single external-process exception).
//!
//! `unsafe` is forbidden workspace-wide, so Word's COM automation is not called from Rust. Instead a small
//! generated PowerShell script does the late-bound COM calls:
//!
//! 1. remembers the running `WINWORD` processes, creates `Word.Application`, and prints `HM_PID=<pid>` of the
//!    Word process it started (new `WINWORD` process, or `GetWindowThreadProcessId(Application.Hwnd)`);
//! 2. `Visible = false`, `AutomationSecurity = 3` (msoAutomationSecurityForceDisable: no macros run), `DisplayAlerts = 0` (wdAlertsNone);
//! 3. `Documents.Open(path, ConfirmConversions=false, ReadOnly=true, AddToRecentFiles=false,
//!    PasswordDocument=<dummy>)` — the dummy password makes protected files fail instead of prompting;
//! 4. `SaveAs2(tmp.docx, 16)` (wdFormatDocumentDefault), `Close(false)`;
//! 5. `finally { $word.Quit(0) }` on every path, then releases the COM object.
//!
//! The script travels as `-EncodedCommand` (UTF-16LE base64), so no command-line quoting is involved; inside it,
//! paths are PowerShell single-quoted literals (`'` doubled). The Rust side waits with a strict timeout; on
//! timeout it kills the PowerShell process **and** the Word process the script reported, so no invisible Word is
//! left behind. Originals are opened read-only and never modified.

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Default conversion timeout.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WordComError {
    /// Microsoft Word is not installed (or this is not Windows).
    #[error("microsoft word not available")]
    WordNotInstalled,
    /// Word did not finish in time; the Word process was closed.
    #[error("word conversion timed out")]
    Timeout,
    /// Word could not open or save the file (corrupt, protected, not a Word file).
    #[error("word could not convert the file")]
    Failed,
}

/// Escapes a value for a PowerShell single-quoted string literal. `None` for values that cannot be passed safely
/// (control characters such as newlines or NUL).
pub fn ps_single_quoted(value: &str) -> Option<String> {
    if value.chars().any(|c| c.is_control()) {
        return None;
    }
    // PowerShell also treats the typographic quotes U+2018/2019/201A/201B as single quotes.
    let mut out = String::with_capacity(value.len() + 2);
    out.push('\'');
    for c in value.chars() {
        if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') {
            out.push(c);
        }
        out.push(c);
    }
    out.push('\'');
    Some(out)
}

/// The PowerShell conversion script for `src` → `dst`.
pub fn conversion_script(src: &Path, dst: &Path) -> Option<String> {
    let src = ps_single_quoted(&src.to_string_lossy())?;
    let dst = ps_single_quoted(&dst.to_string_lossy())?;
    Some(format!(
        r#"$ErrorActionPreference = 'Stop'
$src = {src}
$dst = {dst}
$before = @(Get-Process -Name WINWORD -ErrorAction SilentlyContinue | ForEach-Object {{ $_.Id }})
$word = $null
try {{
  $word = New-Object -ComObject Word.Application
}} catch {{
  [Console]::Out.WriteLine('HM_NO_WORD'); [Console]::Out.Flush(); exit 3
}}
try {{
  $wordPid = 0
  $new = @(Get-Process -Name WINWORD -ErrorAction SilentlyContinue | Where-Object {{ $before -notcontains $_.Id }})
  if ($new.Count -gt 0) {{ $wordPid = $new[0].Id }}
  if ($wordPid -eq 0) {{
    try {{
      $sig = '[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);'
      $native = Add-Type -MemberDefinition $sig -Name 'HmWordWin' -Namespace 'HahnMatek' -PassThru
      $p = [uint32]0
      [void]$native::GetWindowThreadProcessId([IntPtr]$word.Hwnd, [ref]$p)
      $wordPid = $p
    }} catch {{ }}
  }}
  [Console]::Out.WriteLine("HM_PID=$wordPid"); [Console]::Out.Flush()
  $word.Visible = $false
  $word.AutomationSecurity = 3
  $word.DisplayAlerts = 0
  $doc = $word.Documents.Open($src, $false, $true, $false, 'hm-no-password')
  $doc.SaveAs2($dst, 16)
  $doc.Close($false)
  [Console]::Out.WriteLine('HM_OK'); [Console]::Out.Flush()
}} catch {{
  [Console]::Out.WriteLine('HM_FAIL'); [Console]::Out.Flush(); exit 4
}} finally {{
  if ($word -ne $null) {{
    try {{ $word.Quit(0) }} catch {{ }}
    [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($word)
  }}
}}
"#
    ))
}

/// `-EncodedCommand` payload: base64 of the UTF-16LE script.
pub fn encode_command(script: &str) -> String {
    use base64::Engine as _;
    let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// Converts `src` (`.doc`) to `dst` (`.docx`) with Microsoft Word. Non-Windows: always `WordNotInstalled`.
pub fn convert_doc_to_docx(src: &Path, dst: &Path, timeout: Duration) -> Result<(), WordComError> {
    #[cfg(windows)]
    {
        let script = conversion_script(src, dst).ok_or(WordComError::Failed)?;
        let mut cmd = Command::new("powershell.exe");
        cmd.args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-EncodedCommand",
            &encode_command(&script),
        ]);
        {
            use std::os::windows::process::CommandExt as _;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        run_converter(cmd, timeout)?;
        if dst.is_file() {
            Ok(())
        } else {
            Err(WordComError::Failed)
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (src, dst, timeout);
        Err(WordComError::WordNotInstalled)
    }
}

/// Runs the converter process, reading its `HM_*` protocol lines; enforces `timeout` and on expiry kills the
/// process and the reported Word PID. Platform-neutral so the timeout/kill logic is unit-tested everywhere.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn run_converter(mut cmd: Command, timeout: Duration) -> Result<(), WordComError> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(_) => return Err(WordComError::WordNotInstalled),
    };
    let (tx, rx) = mpsc::channel::<String>();
    if let Some(stdout) = child.stdout.take() {
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
    }
    let started = Instant::now();
    let mut word_pid: Option<u32> = None;
    let mut ok = false;
    let mut no_word = false;
    let mut handle = |line: String, word_pid: &mut Option<u32>| match line.trim() {
        "HM_OK" => ok = true,
        "HM_NO_WORD" => no_word = true,
        l => {
            if let Some(pid) = l.strip_prefix("HM_PID=").and_then(|p| p.parse::<u32>().ok())
                && pid != 0
            {
                *word_pid = Some(pid);
            }
        }
    };
    loop {
        while let Ok(line) = rx.try_recv() {
            handle(line, &mut word_pid);
        }
        match child.try_wait() {
            Ok(Some(_status)) => break,
            Ok(None) => {}
            Err(_) => break,
        }
        if started.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            while let Ok(line) = rx.try_recv() {
                handle(line, &mut word_pid);
            }
            if let Some(pid) = word_pid {
                kill_pid(pid);
            }
            return Err(WordComError::Timeout);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    // drain what the reader thread still has
    let deadline = Instant::now() + Duration::from_millis(500);
    while let Ok(line) = rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        handle(line, &mut word_pid);
    }
    if ok {
        Ok(())
    } else if no_word {
        Err(WordComError::WordNotInstalled)
    } else {
        Err(WordComError::Failed)
    }
}

/// Force-terminates the Word process the script started.
#[cfg_attr(not(windows), allow(dead_code))]
fn kill_pid(pid: u32) {
    #[cfg(windows)]
    let mut cmd = {
        let mut c = Command::new("taskkill");
        c.args(["/PID", &pid.to_string(), "/F", "/T"]);
        use std::os::windows::process::CommandExt as _;
        c.creation_flags(0x0800_0000);
        c
    };
    #[cfg(not(windows))]
    let mut cmd = {
        let mut c = Command::new("kill");
        c.args(["-9", &pid.to_string()]);
        c
    };
    let _ = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn single_quotes_are_doubled_and_control_chars_rejected() {
        assert_eq!(
            ps_single_quoted(r"C:\Dolgozatok\Kati's témazáró.doc").unwrap(),
            r"'C:\Dolgozatok\Kati''s témazáró.doc'"
        );
        assert_eq!(ps_single_quoted("a\u{2019}b").unwrap(), "'a\u{2019}\u{2019}b'");
        assert_eq!(
            ps_single_quoted("$(Remove-Item x)").unwrap(),
            "'$(Remove-Item x)'"
        );
        assert!(ps_single_quoted("a\nb").is_none());
        assert!(ps_single_quoted("a\0b").is_none());
    }

    #[test]
    fn script_guarantees_quit_and_reports_pid_first() {
        let s = conversion_script(Path::new(r"C:\a\régi.doc"), Path::new(r"C:\t\x.docx")).unwrap();
        assert!(s.contains(r"$src = 'C:\a\régi.doc'"));
        assert!(s.contains("SaveAs2($dst, 16)"));
        assert!(s.contains("Documents.Open($src, $false, $true, $false"));
        assert!(s.contains("DisplayAlerts = 0"));
        assert!(s.contains("Visible = $false"));
        // Macros of an untrusted .doc must never run: force-disable before the document is opened.
        let sec = s.find("$word.AutomationSecurity = 3").unwrap();
        assert!(s.find("Visible = $false").unwrap() < sec);
        assert!(sec < s.find("Documents.Open").unwrap());
        let pid = s.find("HM_PID=").unwrap();
        let open = s.find("Documents.Open").unwrap();
        let fin = s.find("finally").unwrap();
        let quit = s.find("$word.Quit(0)").unwrap();
        assert!(pid < open && open < fin && fin < quit);
        assert!(conversion_script(Path::new("a\nb.doc"), Path::new("x.docx")).is_none());
    }

    #[test]
    fn encoded_command_is_utf16le_base64() {
        use base64::Engine as _;
        let enc = encode_command("ő");
        let raw = base64::engine::general_purpose::STANDARD.decode(enc).unwrap();
        assert_eq!(raw, vec![0x51, 0x01]);
    }

    #[cfg(not(windows))]
    #[test]
    fn non_windows_reports_word_not_installed() {
        assert_eq!(
            convert_doc_to_docx(Path::new("a.doc"), Path::new("a.docx"), DEFAULT_TIMEOUT),
            Err(WordComError::WordNotInstalled)
        );
    }

    #[cfg(unix)]
    #[test]
    fn runner_protocol_and_timeout_kill() {
        // success line
        let mut ok = Command::new("sh");
        ok.args(["-c", "echo HM_PID=0; echo HM_OK"]);
        assert_eq!(run_converter(ok, Duration::from_secs(10)), Ok(()));
        // Word missing
        let mut none = Command::new("sh");
        none.args(["-c", "echo HM_NO_WORD; exit 3"]);
        assert_eq!(
            run_converter(none, Duration::from_secs(10)),
            Err(WordComError::WordNotInstalled)
        );
        // failure
        let mut fail = Command::new("sh");
        fail.args(["-c", "echo HM_FAIL; exit 4"]);
        assert_eq!(
            run_converter(fail, Duration::from_secs(10)),
            Err(WordComError::Failed)
        );
        // hang: the "Word" process (a sleeping child whose PID is reported) must be killed on timeout
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("pid");
        let mut hang = Command::new("sh");
        hang.args([
            "-c",
            &format!(
                "sleep 30 & echo $! > '{}'; echo HM_PID=$!; wait",
                pid_file.display()
            ),
        ]);
        let started = Instant::now();
        assert_eq!(
            run_converter(hang, Duration::from_millis(700)),
            Err(WordComError::Timeout)
        );
        assert!(started.elapsed() < Duration::from_secs(10));
        let pid = std::fs::read_to_string(&pid_file).unwrap().trim().to_string();
        // the orphan must be gone (allow a moment for the kill to land)
        let mut alive = true;
        for _ in 0..40 {
            alive = Path::new(&format!("/proc/{pid}")).exists()
                && !std::fs::read_to_string(format!("/proc/{pid}/stat"))
                    .unwrap_or_default()
                    .contains(") Z");
            if !alive {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(!alive, "the reported process {pid} survived the timeout");
    }
}
