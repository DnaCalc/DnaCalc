# Workbook structure protection through the object model (dc-7z17s). A job for tools/excel-session, as
# ../entry-formats-2026-12-22/job.ps1; it uses no VBA. Writes beside $Result:
#   structure.tsv    what Workbook.Protect and Unprotect answer, and what a protected structure refuses
#   book-*.xlsx      a book saved under each kind of protection, for workbookProtection
#   selection.tsv    EnableSelection, and the saved selectLockedCells and selectUnlockedCells
param([Parameter(Mandatory)]$OwnedExcel, [Parameter(Mandatory)][string]$Result)
$ErrorActionPreference = 'Stop'
$app = $OwnedExcel
$Out = Split-Path $Result
$M = [Type]::Missing
$rows = New-Object System.Collections.Generic.List[string]
$wb = $null
function State { "structure=$($wb.ProtectStructure) windows=$($wb.ProtectWindows)" }
function Ask($case, [scriptblock]$do) {
 $answer = try { $r = & $do; if ($null -eq $r) { 'ok' } else { "ok $r" } }
 catch { $e = $_.Exception; while ($e.InnerException) { $e = $e.InnerException }; "0x$('{0:X8}' -f $e.HResult) $($e.Message -replace '\s+', ' ')" }
 $script:rows.Add(($case, $answer, (State)) -join "`t")
}
function New-Book {
 if ($script:wb) { $script:wb.Close($false) }
 $script:wb = $app.Workbooks.Add()
 while ($wb.Worksheets.Count -lt 3) { [void]$wb.Worksheets.Add($M, $wb.Worksheets.Item($wb.Worksheets.Count)) }
 $wb.Worksheets.Item(1).Range('A1').Value2 = 1
}
try {
 $app.DisplayAlerts = $false
 $rows.Add("case`tanswer`tstate after")

 # Arguments: password, structure, windows.
 $kinds = [ordered]@{
  'none'           = { $wb.Protect() }
  'structure'      = { $wb.Protect($M, $true) }
  'structure-off'  = { $wb.Protect($M, $false) }
  'windows'        = { $wb.Protect($M, $false, $true) }
  'both'           = { $wb.Protect($M, $true, $true) }
  'password'       = { $wb.Protect('abc', $true) }
  'password-only'  = { $wb.Protect('abc') }
  'empty-password' = { $wb.Protect('', $true) }
  'number'         = { $wb.Protect(123, $true) }
 }
 foreach ($k in $kinds.Keys) {
  New-Book
  Ask "protect $k" $kinds[$k]
  $wb.SaveAs((Join-Path $Out "book-$k.xlsx"), 51)
  Ask "saved=$($wb.Saved) protect $k again" $kinds[$k]
  Ask "protect $k then unprotect wrong" { $wb.Unprotect('nope') }
  Ask "protect $k then unprotect ABC" { $wb.Unprotect('ABC') }
  if ($k -notin 'password', 'password-only', 'number') { Ask "protect $k then unprotect with none" { $wb.Unprotect() } }
  if ($k -eq 'number') { Ask 'protect number then unprotect 123 as a number' { $wb.Unprotect(123) }; Ask 'protect number then unprotect 123 as text' { $wb.Unprotect('123') } }
  Ask "protect $k then unprotect abc" { $wb.Unprotect('abc') }
  Ask "protect $k then unprotect again" { $wb.Unprotect() }
 }

 # Protect again over a password: another password, and none.
 New-Book; $wb.Protect('abc', $true)
 Ask 'password, then protect with another' { $wb.Protect('xyz', $true) }
 Ask 'password, then protect structure off' { $wb.Protect('abc', $false) }
 Ask 'then unprotect abc' { $wb.Unprotect('abc') }
 New-Book; $wb.Protect($M, $true)
 Ask 'no password, then protect with one' { $wb.Protect('xyz', $true) }
 Ask 'then unprotect wrong' { $wb.Unprotect('nope') }

 # What a protected structure refuses.
 New-Book; $wb.Protect('abc', $true)
 $s = $wb.Worksheets.Item(1)
 Ask 'Worksheets.Add' { [void]$wb.Worksheets.Add() }
 Ask 'Charts.Add' { [void]$wb.Charts.Add() }
 Ask 'Copy in the book' { $s.Copy($s) }
 Ask 'Move in the book' { $s.Move($M, $wb.Worksheets.Item(3)) }
 Ask 'Name' { $s.Name = 'Other' }
 Ask 'Name, the same' { $s.Name = $s.Name }
 Ask 'Visible = hidden' { $s.Visible = 0 }
 Ask 'Delete' { [void]$s.Delete() }
 Ask 'Tab.Color' { $s.Tab.Color = 255 }
 Ask 'Range.Value2' { $s.Range('B1').Value2 = 2 }
 Ask 'Names.Add' { [void]$wb.Names.Add('N', '=1') }
 Ask 'Worksheet.Protect' { $s.Protect() }
 Ask 'Worksheet.Unprotect' { $s.Unprotect() }
 Ask 'Copy to a new book' { $s.Copy(); $n = $app.ActiveWorkbook; $t = "structure=$($n.ProtectStructure)"; $n.Close($false); $t }
 Ask 'Move to a new book' { $s.Move() }

 # Selecting locked and unlocked cells on a protected sheet.
 $sel = New-Object System.Collections.Generic.List[string]
 $sel.Add("EnableSelection`tselected locked`tselected unlocked`tafter reopen`txml")
 foreach ($e in 0, 1, -4142) {
  New-Book; $s = $wb.Worksheets.Item(1); $s.Activate()
  $s.Range('B2').Locked = $false; $s.Range('C3').Select() | Out-Null
  $s.EnableSelection = $e; $s.Protect('abc')
  $a = try { [void]$s.Range('A1').Select(); $app.ActiveCell.Address($false, $false) } catch { 'error' }
  $b = try { [void]$s.Range('B2').Select(); $app.ActiveCell.Address($false, $false) } catch { 'error' }
  $f = Join-Path $Out "selection$e.xlsx"; $wb.SaveAs($f, 51); $wb.Close($false); $script:wb = $null
  $wb = $app.Workbooks.Open($f)
  $sel.Add(($e, $a, $b, $wb.Worksheets.Item(1).EnableSelection, "see selection$e.xlsx") -join "`t")
 }
 [IO.File]::WriteAllLines((Join-Path $Out 'selection.tsv'), $sel)
 [IO.File]::WriteAllLines($Result, @('{"done":true}'))
}
finally {
 [IO.File]::WriteAllLines((Join-Path $Out 'structure.tsv'), $rows)
 if ($wb) { $wb.Close($false) }
}
