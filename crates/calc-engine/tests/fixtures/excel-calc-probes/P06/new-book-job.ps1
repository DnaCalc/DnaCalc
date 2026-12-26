# Does an untouched new workbook give way to the first file opened, so that the file sets Application.Calculation?
# Run by tools/excel-session (submit.ps1 -FreshRequired); it closes only workbooks it made and changes no setting that
# outlives the job. `beside` tells what is open before the file: nothing, a new workbook nobody touched, one with an
# entry, or one whose mode was set. The files hold A1 = 5, B1 = A1+1 with the saved value 2 when manual.
param($OwnedExcel,[Parameter(Mandatory)][string]$Directory,[Parameter(Mandatory)][string]$Result)
$ErrorActionPreference='Stop'
$excel=$OwnedExcel
[void][IO.Directory]::CreateDirectory($Directory)
$automatic=-4105;$manual=-4135
function Close-All { while($excel.Workbooks.Count -gt 0){$excel.Workbooks.Item(1).Close($false)} }
function Mode { try{$excel.Calculation}catch{'error'} }
$rows=@()
foreach($kind in 'manual','automatic'){
    Close-All
    $book=$excel.Workbooks.Add()
    $sheet=$book.Worksheets.Item(1)
    $excel.Calculation=$manual;$excel.CalculateBeforeSave=$false
    $sheet.Range('A1').Value2=1;$sheet.Range('B1').Formula='=A1+1';$sheet.Range('A1').Value2=5
    if($kind -eq 'automatic'){$excel.Calculation=$automatic}
    $path=Join-Path $Directory "$kind.xlsx"
    if(Test-Path -LiteralPath $path){throw "$path exists; give a new directory."}
    $book.SaveAs($path,51)
}
foreach($kind in 'manual','automatic'){
    foreach($beside in 'nothing','untouched','entry','mode set'){
        Close-All
        $new=$null
        if($beside -ne 'nothing'){$new=$excel.Workbooks.Add()}
        if($beside -eq 'entry'){$new.Worksheets.Item(1).Range('A1').Value2=1}
        # The other mode than the file's, so that a change shows.
        if($beside -eq 'mode set'){$excel.Calculation=if($kind -eq 'manual'){$automatic}else{$manual}}
        $before=Mode
        $file=$excel.Workbooks.Open((Join-Path $Directory "$kind.xlsx"),0,$true)
        $rows+=[ordered]@{file=$kind;beside=$beside;mode_before=$before;mode_after=(Mode);b1=$file.Worksheets.Item(1).Range('B1').Value2;
            open_workbooks=@(1..$excel.Workbooks.Count|ForEach-Object{$excel.Workbooks.Item($_).Name})}
    }
}
Close-All
$output=[ordered]@{excel_build=[string]$excel.Build;rows=$rows;
    limits='The new workbook is made by Workbooks.Add. The Book1 that Excel itself starts with, and a file opened from the File menu, are not asked.'}
[IO.File]::WriteAllText($Result,((ConvertTo-Json -InputObject $output -Depth 6)+"`n"),[Text.UTF8Encoding]::new($false))
