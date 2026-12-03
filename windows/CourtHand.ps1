<#
.SYNOPSIS
  CourtHand for Windows: put a Word document in, get the court's formatted Word document (and its PDF) out.

.DESCRIPTION
  A small window over `fb word` (docs/WORD.md):
    * pick the court and the kind of document (and the judge, where CourtHand knows the judge's own rules);
    * "Get a starter Word file" writes a Word file with a table of case details and sample text to replace;
    * "Format my Word file" reads your filled-in Word file and writes "<name> (formatted).docx" and its PDF next to
      it, laid out by Microsoft Word, then opens it in Word.
  Started from the CourtHand desktop shortcut (Install-CourtHand.ps1) or "CourtHand.cmd".
#>
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
[System.Windows.Forms.Application]::EnableVisualStyles()

$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$fb = Join-Path $root "tools\fb\target\release\fb.exe"
$env:FB_ROOT = $root
$env:Path = [Environment]::GetEnvironmentVariable("Path", "User") + ";" + [Environment]::GetEnvironmentVariable("Path", "Machine")

if (-not (Test-Path $fb)) {
  [System.Windows.Forms.MessageBox]::Show("CourtHand is not set up yet. Double-click 'Install CourtHand' in the windows folder first.",
    "CourtHand", "OK", "Warning") | Out-Null
  exit 1
}

# ---------------------------------------------------------------- running fb
function Run-Fb([string[]]$fbArgs) {
  $psi = New-Object System.Diagnostics.ProcessStartInfo
  $psi.FileName = $fb
  $psi.Arguments = ($fbArgs | ForEach-Object { '"' + ($_ -replace '"', '\"') + '"' }) -join " "
  $psi.UseShellExecute = $false
  $psi.RedirectStandardOutput = $true
  $psi.RedirectStandardError = $true
  $psi.CreateNoWindow = $true
  $psi.WorkingDirectory = $root
  $p = [System.Diagnostics.Process]::Start($psi)
  $outTask = $p.StandardOutput.ReadToEndAsync()
  $errTask = $p.StandardError.ReadToEndAsync()
  while (-not $p.HasExited) {
    [System.Windows.Forms.Application]::DoEvents()
    Start-Sleep -Milliseconds 100
  }
  $p.WaitForExit()
  return [pscustomobject]@{ Code = $p.ExitCode; Out = $outTask.Result; Err = $errTask.Result }
}

# ---------------------------------------------------------------- courts, doc types, judges
$index = Get-Content -Raw -LiteralPath (Join-Path $root "data\index.json") | ConvertFrom-Json
$courts = @()
foreach ($prop in $index.courts.PSObject.Properties) {
  $c = $prop.Value
  $dir = Join-Path $root $c.path
  # only courts with at least one Word template
  if (Get-ChildItem -LiteralPath $dir -Recurse -Directory -Filter docx -ErrorAction SilentlyContinue | Select-Object -First 1) {
    $courts += [pscustomobject]@{ Alias = $prop.Name; Name = $c.name; Label = "$($c.name) ($($prop.Name))" }
  }
}
$courts = $courts | Sort-Object Name

function Doc-Types([string]$alias) {
  $r = Run-Fb @("find", $alias)
  $list = @()
  foreach ($line in ($r.Out -split "`r?`n")) {
    if ($line -match "^  doctype: ([^\t]+)\t[^\t]*\t(.+)$") {
      $dt = $Matches[1].Trim(); $folder = $Matches[2].Trim()
      if ($dt -ne "." -and (Test-Path (Join-Path (Join-Path $root $folder) "docx"))) { $list += $dt }
    }
  }
  return $list
}

function Judges([string]$alias) {
  $r = Run-Fb @("judges", "list", $alias)
  $list = @()
  if ($r.Code -ne 0) { return $list }
  foreach ($line in ($r.Out -split "`r?`n")) {
    $f = $line -split "`t"
    if ($f.Count -ge 2 -and $f[0] -ne "") { $list += [pscustomobject]@{ Slug = $f[0]; Label = $f[1] } }
  }
  return $list
}

# ---------------------------------------------------------------- the window
$form = New-Object System.Windows.Forms.Form
$form.Text = "CourtHand"
$form.Size = New-Object System.Drawing.Size(720, 560)
$form.StartPosition = "CenterScreen"
$form.Font = New-Object System.Drawing.Font("Segoe UI", 10)

function Label($text, $y) {
  $l = New-Object System.Windows.Forms.Label
  $l.Text = $text; $l.Location = New-Object System.Drawing.Point(16, $y); $l.AutoSize = $true
  $form.Controls.Add($l)
}
function Combo($y) {
  $c = New-Object System.Windows.Forms.ComboBox
  $c.Location = New-Object System.Drawing.Point(170, ($y - 3)); $c.Width = 510
  $c.DropDownStyle = "DropDownList"
  $form.Controls.Add($c)
  return $c
}

Label "Court" 20
$courtBox = Combo 20
$courtBox.DropDownStyle = "DropDown"
$courtBox.AutoCompleteMode = "SuggestAppend"
$courtBox.AutoCompleteSource = "ListItems"
$courtBox.DisplayMember = "Label"
$courts | ForEach-Object { [void]$courtBox.Items.Add($_) }

Label "Kind of document" 60
$typeBox = Combo 60

Label "Judge (optional)" 100
$judgeBox = Combo 100
$judgeBox.DisplayMember = "Label"

Label "Paper" 140
$paperBox = Combo 140
@("memorandum (the motion)", "opposition", "reply") | ForEach-Object { [void]$paperBox.Items.Add($_) }
$paperBox.SelectedIndex = 0

$starterBtn = New-Object System.Windows.Forms.Button
$starterBtn.Text = "1. Get a starter Word file"
$starterBtn.Location = New-Object System.Drawing.Point(16, 185); $starterBtn.Size = New-Object System.Drawing.Size(320, 40)
$form.Controls.Add($starterBtn)

$formatBtn = New-Object System.Windows.Forms.Button
$formatBtn.Text = "2. Format my Word file"
$formatBtn.Location = New-Object System.Drawing.Point(360, 185); $formatBtn.Size = New-Object System.Drawing.Size(320, 40)
$form.Controls.Add($formatBtn)

$log = New-Object System.Windows.Forms.TextBox
$log.Multiline = $true; $log.ReadOnly = $true; $log.ScrollBars = "Vertical"
$log.Location = New-Object System.Drawing.Point(16, 240); $log.Size = New-Object System.Drawing.Size(664, 260)
$log.Font = New-Object System.Drawing.Font("Consolas", 9)
$log.Text = "Pick the court and the kind of document.`r`n`r`n" +
  "No Word file yet? Click 1: you get a Word file with a table of case details on top and sample text below. " +
  "Fill in the table, replace the sample text with yours, and save.`r`n`r`n" +
  "Then click 2 and pick your file. CourtHand writes '<your file> (formatted).docx' and a PDF next to it, " +
  "laid out by Microsoft Word, and opens it.`r`n`r`n" +
  "CourtHand formats; it does not check your law, facts or citations, and it is not legal advice."
$form.Controls.Add($log)

function Say([string]$text) {
  $log.AppendText(($text -replace "`r?`n", "`r`n") + "`r`n")
}

function Selected-Court {
  $c = $courtBox.SelectedItem
  if ($c -is [string] -or -not $c) {
    $t = $courtBox.Text.Trim()
    $c = $courts | Where-Object { $_.Label -eq $t -or $_.Alias -eq $t } | Select-Object -First 1
  }
  return $c
}

$courtBox.Add_SelectedIndexChanged({
  $c = Selected-Court
  $typeBox.Items.Clear(); $judgeBox.Items.Clear()
  if (-not $c) { return }
  $form.Cursor = "WaitCursor"
  foreach ($t in (Doc-Types $c.Alias)) { [void]$typeBox.Items.Add($t) }
  if ($typeBox.Items.Count -gt 0) { $typeBox.SelectedIndex = 0 }
  [void]$judgeBox.Items.Add([pscustomobject]@{ Slug = ""; Label = "(no judge: the court's own format)" })
  foreach ($j in (Judges $c.Alias)) { [void]$judgeBox.Items.Add($j) }
  $judgeBox.SelectedIndex = 0
  $form.Cursor = "Default"
})

function Ready {
  $c = Selected-Court
  if (-not $c) { Say "Pick a court first."; return $null }
  if (-not $typeBox.SelectedItem) { Say "Pick the kind of document first."; return $null }
  return @{ Alias = $c.Alias; Type = [string]$typeBox.SelectedItem }
}

$starterBtn.Add_Click({
  $r = Ready; if (-not $r) { return }
  $dlg = New-Object System.Windows.Forms.SaveFileDialog
  $dlg.Filter = "Word document (*.docx)|*.docx"
  $dlg.FileName = "$($r.Alias) $($r.Type).docx"
  $dlg.InitialDirectory = [Environment]::GetFolderPath("MyDocuments")
  if ($dlg.ShowDialog() -ne "OK") { return }
  if (Test-Path -LiteralPath $dlg.FileName) {
    Say "That file already exists. CourtHand never writes over a Word file; pick a new name."
    return
  }
  $form.Cursor = "WaitCursor"
  Say "Making a starter for $($r.Alias) $($r.Type)..."
  $res = Run-Fb @("word", "starter", $r.Alias, $r.Type, $dlg.FileName)
  $form.Cursor = "Default"
  Say ($res.Out + $res.Err)
  if ($res.Code -eq 0) { Start-Process -FilePath $dlg.FileName }
})

$formatBtn.Add_Click({
  $r = Ready; if (-not $r) { return }
  $dlg = New-Object System.Windows.Forms.OpenFileDialog
  $dlg.Filter = "Word document (*.docx)|*.docx"
  $dlg.InitialDirectory = [Environment]::GetFolderPath("MyDocuments")
  if ($dlg.ShowDialog() -ne "OK") { return }
  $in = $dlg.FileName
  $out = Join-Path (Split-Path -Parent $in) (([System.IO.Path]::GetFileNameWithoutExtension($in)) + " (formatted).docx")
  $fbArgs = @("word", "format", $r.Alias, $r.Type, $in, $out)
  $j = $judgeBox.SelectedItem
  if ($j -and $j.Slug -ne "") {
    $fbArgs += @("--judge", $j.Slug)
    $paper = ([string]$paperBox.SelectedItem).Split(" ")[0]
    $fbArgs += @("--paper", $paper)
  }
  $form.Cursor = "WaitCursor"
  Say "Formatting $in ... (Word lays out the pages; a long brief takes a minute)"
  $res = Run-Fb $fbArgs
  $form.Cursor = "Default"
  Say ($res.Out + $res.Err)
  if ($res.Code -eq 0) {
    Say "Done. Read every page before you file: CourtHand formats; it does not check your law, facts or citations."
    Start-Process -FilePath $out
  } else {
    Say "Not formatted. The lines above say what to fix in your Word file."
  }
})

[void]$form.ShowDialog()
