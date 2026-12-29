use super::shell;
use crate::driver::parse_uia_elements_json;
use anyhow::Result;
use bot_core::UiElement;

/// 通过 Windows UI Automation 抓取焦点窗口的可见可交互控件树。
pub(super) fn inspect_focused_window(max_elements: usize) -> Result<Vec<UiElement>> {
    let limit = max_elements.clamp(1, 120);
    let script = format!(
        r#"
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
$root = [System.Windows.Automation.AutomationElement]::FocusedElement
if ($null -eq $root) {{ '[]'; exit 0 }}
$walker = [System.Windows.Automation.TreeWalker]::ControlViewWalker
while ($true) {{
  $p = $walker.GetParent($root)
  if ($null -eq $p -or ($p.Current.ControlType.ProgrammaticName -eq 'ControlType.Pane' -and $p.Current.Name -eq 'Desktop 1')) {{ break }}
  if ($root.Current.ControlType.ProgrammaticName -eq 'ControlType.Window') {{ break }}
  $root = $p
}}
$all = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
$res = @()
foreach ($el in $all) {{
  if ($res.Count -ge {limit}) {{ break }}
  try {{
    $cur = $el.Current
    if ($cur.IsOffscreen) {{ continue }}
    $r = $cur.BoundingRectangle
    if ($r.Width -lt 6 -or $r.Height -lt 6) {{ continue }}
    $ct = $cur.ControlType.ProgrammaticName -replace '^ControlType\.',''
    if ($ct -notin @('Button','Edit','Hyperlink','MenuItem','TabItem','CheckBox','ComboBox','ListItem','Text','Document')) {{ continue }}
    $res += [PSCustomObject]@{{
      name = $cur.Name
      control_type = $ct
      automation_id = $cur.AutomationId
      x = [int]$r.X
      y = [int]$r.Y
      width = [int]$r.Width
      height = [int]$r.Height
      enabled = [bool]$cur.IsEnabled
    }}
  }} catch {{}}
}}
$res | ConvertTo-Json -Compress
"#
    );
    let out = shell::run_powershell(&script, None, 15)?;
    let mut elements = parse_uia_elements_json(&out.stdout, limit);
    // 按可交互性优先级排序（按钮/输入框/链接优先，纯静态文本靠后）并重编 1-based SoM ID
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
