use super::ffi;
use crate::driver::parse_uia_elements_json;
use anyhow::{bail, Result};
use bot_core::UiElement;
use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{Mutex, OnceLock},
};

struct UiaWorker {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl Drop for UiaWorker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

static UIA_WORKER: OnceLock<Mutex<Option<UiaWorker>>> = OnceLock::new();

const WORKER_SCRIPT: &str = r#"
[Console]::InputEncoding = [System.Text.UTF8Encoding]::new($false)
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
$allowed = @('Button','Edit','Hyperlink','MenuItem','TabItem','CheckBox','ComboBox','ListItem','Text','Document')
while ($null -ne ($line = [Console]::In.ReadLine())) {
  $parts = $line.Split(',')
  $hwndVal = [Int64]$parts[0]
  $limit = [int]$parts[1]
  try {
    $root = if ($hwndVal -ne 0) {
      [System.Windows.Automation.AutomationElement]::FromHandle([IntPtr]$hwndVal)
    } else {
      [System.Windows.Automation.AutomationElement]::FocusedElement
    }
    if ($null -eq $root) { [Console]::Out.WriteLine('[]'); [Console]::Out.Flush(); continue }
    $all = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    $res = New-Object System.Collections.Generic.List[object]
    foreach ($el in $all) {
      if ($res.Count -ge $limit) { break }
      try {
        $cur = $el.Current
        if ($cur.IsOffscreen -or (-not $cur.IsEnabled)) { continue }
        $r = $cur.BoundingRectangle
        if ([double]::IsInfinity($r.Width) -or [double]::IsNaN($r.Width) -or $r.Width -lt 6 -or $r.Height -lt 6) { continue }
        $ct = $cur.ControlType.ProgrammaticName -replace '^ControlType\.',''
        if ($allowed -notcontains $ct) { continue }
        $res.Add([PSCustomObject]@{
          name = $cur.Name; control_type = $ct; automation_id = $cur.AutomationId;
          x = [int]$r.X; y = [int]$r.Y; width = [int]$r.Width; height = [int]$r.Height; enabled = [bool]$cur.IsEnabled
        })
      } catch {}
    }
    if ($res.Count -eq 0) { [Console]::Out.WriteLine('[]') } else { [Console]::Out.WriteLine(($res | ConvertTo-Json -Compress)) }
  } catch { [Console]::Out.WriteLine('[]') }
  [Console]::Out.Flush()
}
"#;

fn spawn_worker() -> Result<UiaWorker> {
    let mut child = Command::new("powershell")
        .args(["-Sta", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", WORKER_SCRIPT])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let stdin = child.stdin.take().ok_or_else(|| anyhow::anyhow!("无法获取 UIA Worker stdin"))?;
    let stdout = child.stdout.take().ok_or_else(|| anyhow::anyhow!("无法获取 UIA Worker stdout"))?;
    Ok(UiaWorker { child, stdin, stdout: BufReader::new(stdout) })
}

fn query_worker(hwnd: isize, limit: usize) -> Result<String> {
    let lock = UIA_WORKER.get_or_init(|| Mutex::new(None));
    let mut slot = lock.lock().map_err(|_| anyhow::anyhow!("UIA Worker 锁损坏"))?;
    for _ in 0..2 {
        if slot.is_none() {
            *slot = Some(spawn_worker()?);
        }
        if let Some(worker) = slot.as_mut() {
            let req = format!("{hwnd},{limit}\n");
            let mut line = String::new();
            if worker.stdin.write_all(req.as_bytes()).is_ok()
                && worker.stdin.flush().is_ok()
                && worker.stdout.read_line(&mut line).is_ok()
                && !line.trim().is_empty()
            {
                return Ok(line);
            }
            *slot = None; // 管道断开时自动销毁并在下一次循环重建
        }
    }
    bail!("常驻 Windows UIA Worker 响应异常")
}

/// 通过常驻 STA Windows UIA Worker 抓取前台焦点窗口可见控件树（消除冷启动开销，< 50ms 级响应）。
pub(super) fn inspect_focused_window(max_elements: usize) -> Result<Vec<UiElement>> {
    let limit = max_elements.clamp(1, 120);
    let hwnd = unsafe { ffi::GetForegroundWindow() as isize };
    let raw = query_worker(hwnd, limit)?;
    let mut elements = parse_uia_elements_json(&raw, limit);
    elements.sort_by_key(|e| role_priority(&e.control_type));
    for (idx, el) in elements.iter_mut().enumerate() {
        el.id = idx + 1;
    }
    Ok(elements)
}

fn role_priority(control_type: &str) -> u8 {
    match control_type {
        "Button" | "Edit" | "Hyperlink" => 0,
        "ComboBox" | "CheckBox" | "MenuItem" | "TabItem" => 1,
        "ListItem" | "Document" => 2,
        _ => 3,
    }
}
