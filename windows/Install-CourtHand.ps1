<#
.SYNOPSIS
  Set up CourtHand on this Windows computer, for this Windows user only (no administrator rights needed).

.DESCRIPTION
  Run it once by double-clicking "Install CourtHand.cmd" (next to this file). It:
    1. checks that Microsoft Word is installed (CourtHand uses Word to lay out pages and make PDFs);
    2. installs the free helper programs CourtHand needs, with Scoop (https://scoop.sh), into your user folder:
       Git, Pandoc, Poppler, Zip and Unzip;
    3. installs the Rust compiler for your user (https://rustup.rs) and builds CourtHand's engine (fb.exe);
    4. installs CourtHand's free fonts for your user, so Word draws them;
    5. puts a "CourtHand" shortcut on your desktop;
    6. tests the whole chain: a sample Word file in, a formatted Word file and its PDF out.
  Running it again is safe: what is already installed is skipped.

  With no copy of CourtHand next to this script, it downloads one into your user folder (CourtHand).

.PARAMETER Branch
  Which version of CourtHand to download when there is no copy next to this script. Default: master.
#>
param(
  [string]$Branch = "master",
  [string]$Repo = "https://github.com/GlebSoftware/courthand.git"
)

$ErrorActionPreference = "Stop"
Set-StrictMode -Version 2

function Say([string]$msg) { Write-Host ""; Write-Host "== $msg" -ForegroundColor Cyan }
function Ok([string]$msg) { Write-Host "   OK  $msg" -ForegroundColor Green }
function Warn([string]$msg) { Write-Host "   !!  $msg" -ForegroundColor Yellow }
function Stop-With([string]$msg) {
  Write-Host ""
  Write-Host "CourtHand setup stopped: $msg" -ForegroundColor Red
  Write-Host "Nothing you had before was changed. Fix the problem above and run the installer again."
  exit 1
}
function Have([string]$cmd) { [bool](Get-Command $cmd -ErrorAction SilentlyContinue) }
function Refresh-Path {
  $env:Path = [Environment]::GetEnvironmentVariable("Path", "User") + ";" + [Environment]::GetEnvironmentVariable("Path", "Machine")
  $cargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
  if (Test-Path $cargoBin) { $env:Path = "$cargoBin;$env:Path" }
}

# ---------------------------------------------------------------- 1. Word
Say "Checking for Microsoft Word"
$wordReg = Test-Path "Registry::HKEY_CLASSES_ROOT\Word.Application"
if (-not $wordReg) {
  Stop-With "Microsoft Word was not found. Install Microsoft Word (Microsoft 365 or Office 2016 or later) and run this again."
}
Ok "Microsoft Word is installed"

# ---------------------------------------------------------------- 2. helper programs (Scoop)
Say "Installing helper programs (Scoop: Git, Pandoc, Poppler, Zip, Unzip)"
Refresh-Path
if (-not (Have "scoop")) {
  try {
    Set-ExecutionPolicy -Scope CurrentUser -ExecutionPolicy RemoteSigned -Force
  } catch { Warn "Could not set the PowerShell policy for your user ($($_.Exception.Message)); continuing." }
  Invoke-RestMethod -Uri "https://get.scoop.sh" | Invoke-Expression
  Refresh-Path
  if (-not (Have "scoop")) { Stop-With "Scoop did not install. See https://scoop.sh, install it by hand, then run this again." }
}
Ok "Scoop"
foreach ($app in @("git", "pandoc", "poppler", "zip", "unzip")) {
  $probe = @{ git = "git"; pandoc = "pandoc"; poppler = "pdfinfo"; zip = "zip"; unzip = "unzip" }[$app]
  if (Have $probe) { Ok "$app (already installed)"; continue }
  scoop install $app
  Refresh-Path
  if (-not (Have $probe)) { Stop-With "$app did not install (scoop install $app)." }
  Ok $app
}
$pv = (& pandoc --version | Select-Object -First 1)
if ($pv -match "pandoc(\.exe)? (\d+)\.(\d+)") {
  if ([int]$Matches[2] -lt 3 -or ([int]$Matches[2] -eq 3 -and [int]$Matches[3] -lt 6)) {
    scoop update pandoc
    Refresh-Path
  }
}
Ok ((& pandoc --version | Select-Object -First 1))

# ---------------------------------------------------------------- the CourtHand files
Say "Finding CourtHand"
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$root = Split-Path -Parent $here
if (-not (Test-Path (Join-Path $root "data\index.json"))) {
  $root = Join-Path $env:USERPROFILE "CourtHand"
  if (Test-Path (Join-Path $root "data\index.json")) {
    Ok "Updating your copy in $root"
    git -C $root fetch --quiet origin $Branch
    git -C $root checkout --quiet $Branch
    git -C $root pull --quiet --ff-only origin $Branch
  } else {
    Ok "Downloading CourtHand into $root"
    git clone --quiet --branch $Branch $Repo $root
  }
}
if (-not (Test-Path (Join-Path $root "data\index.json"))) { Stop-With "CourtHand's files were not found in $root." }
Ok "CourtHand is in $root"

# ---------------------------------------------------------------- 3. Rust and fb.exe
Say "Building CourtHand's engine (the first time takes a few minutes)"
Refresh-Path
if (-not (Have "cargo")) {
  $init = Join-Path $env:TEMP "rustup-init.exe"
  # the GNU toolchain links on its own: no Visual Studio needed
  Invoke-WebRequest -Uri "https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-gnu/rustup-init.exe" -OutFile $init
  & $init -y --default-host x86_64-pc-windows-gnu --profile minimal
  if ($LASTEXITCODE -ne 0) { Stop-With "The Rust installer failed." }
  Refresh-Path
}
if (-not (Have "cargo")) { Stop-With "Rust (cargo) was not found after installing it. Sign out and in, then run this again." }
Ok ((& cargo --version))
Push-Location $root
try {
  & cargo build --release --manifest-path "tools\fb\Cargo.toml"
  if ($LASTEXITCODE -ne 0) { Stop-With "Building fb.exe failed (the messages above say why)." }
} finally { Pop-Location }
$fb = Join-Path $root "tools\fb\target\release\fb.exe"
if (-not (Test-Path $fb)) { Stop-With "fb.exe was not built." }
Ok "fb.exe"

# ---------------------------------------------------------------- 4. fonts
Say "Installing CourtHand's free fonts for your user"
$fontDir = Join-Path $env:LOCALAPPDATA "Microsoft\Windows\Fonts"
New-Item -ItemType Directory -Force -Path $fontDir | Out-Null
$regKey = "HKCU:\Software\Microsoft\Windows NT\CurrentVersion\Fonts"
if (-not (Test-Path $regKey)) { New-Item -Path $regKey -Force | Out-Null }
$installed = 0
Get-ChildItem -Path (Join-Path $root "fonts") -Recurse -Include *.ttf, *.otf |
  Where-Object { $_.FullName -notmatch "\\tests\\" } |
  ForEach-Object {
    $dest = Join-Path $fontDir $_.Name
    if (-not (Test-Path $dest)) {
      Copy-Item -LiteralPath $_.FullName -Destination $dest
      $kind = if ($_.Extension -eq ".otf") { "OpenType" } else { "TrueType" }
      New-ItemProperty -Path $regKey -Name ("{0} ({1})" -f $_.BaseName, $kind) -Value $dest -PropertyType String -Force | Out-Null
      $installed++
    }
  }
Ok "$installed new font files (Word picks them up the next time it starts)"

# ---------------------------------------------------------------- 5. shortcut
Say "Putting a CourtHand shortcut on your desktop"
$desktop = [Environment]::GetFolderPath("Desktop")
$lnk = Join-Path $desktop "CourtHand.lnk"
$shell = New-Object -ComObject WScript.Shell
$s = $shell.CreateShortcut($lnk)
$s.TargetPath = Join-Path $env:WINDIR "System32\WindowsPowerShell\v1.0\powershell.exe"
$s.Arguments = "-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File `"" + (Join-Path $root "windows\CourtHand.ps1") + "`""
$s.WorkingDirectory = $root
$icon = Join-Path $root "windows\courthand.ico"
if (Test-Path $icon) { $s.IconLocation = $icon }
$s.Description = "Format a Word document for a court"
$s.Save()
Ok $lnk

# ---------------------------------------------------------------- 6. test
Say "Testing: a sample Word file in, a formatted Word file and its PDF out (Word does the layout)"
$env:FB_ROOT = $root
$test = Join-Path $env:TEMP ("courthand-test-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $test | Out-Null
try {
  & $fb word starter cand motion-brief (Join-Path $test "starter.docx")
  if ($LASTEXITCODE -ne 0) { Stop-With "Making a starter Word file failed." }
  & $fb word format cand motion-brief (Join-Path $test "starter.docx") (Join-Path $test "formatted.docx")
  if ($LASTEXITCODE -ne 0) { Stop-With "Formatting the sample failed (the messages above say why)." }
  Ok "formatted.docx and formatted.pdf were made"
} finally {
  Remove-Item -LiteralPath $test -Recurse -Force -ErrorAction SilentlyContinue
}

Write-Host ""
Write-Host "CourtHand is ready. Double-click CourtHand on your desktop." -ForegroundColor Green
