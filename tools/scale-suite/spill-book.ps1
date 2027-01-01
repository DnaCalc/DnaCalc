function Write-SpillBook($Job,$Template,$formula,[scriptblock]$WriteRows,[string]$DefinedNames=''){
    # Reuse the growth harness's dynamic-array metadata and relationships.
    # Only a tiny, locally generated SEQUENCE book is used as the template.
    [IO.File]::Copy($Template,$Job.path,$false)
    $zip=[IO.Compression.ZipFile]::Open($Job.path,[IO.Compression.ZipArchiveMode]::Update)
    try {
        $book=$zip.GetEntry('xl/workbook.xml')
        $reader=[IO.StreamReader]::new($book.Open())
        try {$xml=$reader.ReadToEnd()} finally {$reader.Dispose()}
        if(!$xml.Contains('name="Grid"')){throw 'Unexpected scale workbook'}
        if($DefinedNames){$xml=$xml.Replace('</sheets>','</sheets>'+$DefinedNames)}
        $book.Delete()
        $writer=[IO.StreamWriter]::new($zip.CreateEntry('xl/workbook.xml').Open())
        try {$writer.Write($xml.Replace('name="Grid"','name="Sheet1"'))} finally {$writer.Dispose()}

        $part='xl/worksheets/sheet1.xml'
        $zip.GetEntry($part).Delete()
        $writer=[IO.StreamWriter]::new($zip.CreateEntry($part).Open())
        try {
            $writer.Write('<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>')
            $anchor='<c r="A1"><v>1</v></c>'
            if($null -ne $formula){
                $anchor+='<c r="B1" cm="1"><f t="array" ref="B1">'+$formula+'+$A$1</f></c>'
            }
            & $WriteRows $writer $anchor
            $writer.Write('</sheetData></worksheet>')
        } finally {$writer.Dispose()}
    } finally {$zip.Dispose()}
}
