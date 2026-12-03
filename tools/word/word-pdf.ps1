<#
.SYNOPSIS
  Make the PDF of a .docx with Microsoft Word (Windows), the way Word itself lays it out.

.DESCRIPTION
  Used by `fb render --engine docx` when the PDF converter is Word (FB_PDF=word, the default on Windows; see
  tools/fb/src/engines.rs), by `fb word pdf`, and by tools/check-word.sh on Windows.

  Word runs hidden in an instance of its own: macros are off, no dialog can open, the file is opened read-only from a
  private copy and closed without saving. Word windows you already have open are not touched, and Word is quit only
  when this script started it and nothing else is open in it.

  With -Dests, every bookmark's place in Word's layout is written to that file, one line per bookmark:
  name <TAB> page <TAB> top of its line in points from the top of the page. The multi-pass docx builds read it where
  LibreOffice would give the PDF's named destinations (tools/fb/src/docxpages.rs, needle kind D).

.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File tools\word\word-pdf.ps1 -Docx brief.docx -Pdf brief.pdf
#>
param(
  [Parameter(Mandatory = $true)][string]$Docx,
  [Parameter(Mandatory = $true)][string]$Pdf,
  [string]$Dests = ""
)

$ErrorActionPreference = "Stop"
Set-StrictMode -Version 2

# Word constants (Word object model enumerations)
$wdExportFormatPDF = 17
$wdExportOptimizeForPrint = 0
$wdExportAllDocument = 0
$wdExportDocumentContent = 0
$wdExportCreateWordBookmarks = 2
$wdDoNotSaveChanges = 0
$wdAlertsNone = 0
$msoAutomationSecurityForceDisable = 3
$wdPrintView = 3
$wdActiveEndPageNumber = 3
$wdVerticalPositionRelativeToPage = 6

function Fail([string]$msg) {
  [Console]::Error.WriteLine("word-pdf: $msg")
  exit 1
}

$src = (Resolve-Path -LiteralPath $Docx -ErrorAction SilentlyContinue)
if (-not $src) { Fail "no such file: $Docx" }
$src = $src.ProviderPath
$out = [System.IO.Path]::GetFullPath($Pdf)
$outDir = Split-Path -Parent $out
if (-not (Test-Path -LiteralPath $outDir)) { New-Item -ItemType Directory -Force -Path $outDir | Out-Null }

# a private copy: Word never locks or rewrites the caller's file, and a name with odd characters cannot trip it
$work = Join-Path ([System.IO.Path]::GetTempPath()) ("courthand-word-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $work | Out-Null
$copy = Join-Path $work "in.docx"
$tmpPdf = Join-Path $work "out.pdf"
Copy-Item -LiteralPath $src -Destination $copy

$word = $null
$doc = $null
$code = 0
try {
  try {
    $word = New-Object -ComObject Word.Application
  } catch {
    Fail "Microsoft Word is not installed, or Windows cannot start it ($($_.Exception.Message))"
  }
  $word.Visible = $false
  $word.DisplayAlerts = $wdAlertsNone
  try { $word.AutomationSecurity = $msoAutomationSecurityForceDisable } catch { }
  try { $word.Options.SaveNormalPrompt = $false } catch { }
  try { $word.Options.CheckGrammarAsYouType = $false; $word.Options.CheckSpellingAsYouType = $false } catch { }

  $missing = [System.Reflection.Missing]::Value
  # Open(FileName, ConfirmConversions, ReadOnly, AddToRecentFiles, PasswordDocument, PasswordTemplate, Revert,
  #      WritePasswordDocument, WritePasswordTemplate, Format, Encoding, Visible, OpenAndRepair, DocumentDirection,
  #      NoEncodingDialog)
  $doc = $word.Documents.Open($copy, $false, $true, $false, $missing, $missing, $true, $missing, $missing, $missing,
    $missing, $false, $false, $missing, $true)
  if (-not $doc) { Fail "Word did not open $Docx" }

  try { $doc.ActiveWindow.View.Type = $wdPrintView } catch { }
  $doc.Repaginate()

  if ($Dests -ne "") {
    $lines = New-Object System.Collections.Generic.List[string]
    $doc.Bookmarks.ShowHidden = $true
    foreach ($b in @($doc.Bookmarks)) {
      $r = $b.Range
      $page = $r.Information($wdActiveEndPageNumber)
      $top = $r.Information($wdVerticalPositionRelativeToPage)
      if ($page -gt 0 -and $top -ge 0) {
        $lines.Add(("{0}`t{1}`t{2}" -f $b.Name, $page, ([double]$top).ToString([System.Globalization.CultureInfo]::InvariantCulture)))
      }
    }
    [System.IO.File]::WriteAllLines([System.IO.Path]::GetFullPath($Dests), $lines)
  }

  # ExportAsFixedFormat(OutputFileName, ExportFormat, OpenAfterExport, OptimizeFor, Range, From, To, Item,
  #                     IncludeDocProps, KeepIRM, CreateBookmarks, DocStructureTags, BitmapMissingFonts, UseISO19005_1)
  $doc.ExportAsFixedFormat($tmpPdf, $wdExportFormatPDF, $false, $wdExportOptimizeForPrint, $wdExportAllDocument,
    1, 1, $wdExportDocumentContent, $true, $true, $wdExportCreateWordBookmarks, $true, $true, $false)
  if (-not (Test-Path -LiteralPath $tmpPdf)) { Fail "Word wrote no PDF for $Docx" }
  Copy-Item -LiteralPath $tmpPdf -Destination $out -Force
} catch {
  [Console]::Error.WriteLine("word-pdf: $($_.Exception.Message)")
  $code = 1
} finally {
  if ($doc) {
    try { $doc.Close($wdDoNotSaveChanges) } catch { }
    [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($doc)
  }
  if ($word) {
    $others = 0
    try { $others = $word.Documents.Count } catch { }
    if ($others -eq 0) {
      try { $word.Quit($wdDoNotSaveChanges) } catch { }
    }
    [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($word)
  }
  [GC]::Collect()
  [GC]::WaitForPendingFinalizers()
  Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
}
exit $code
