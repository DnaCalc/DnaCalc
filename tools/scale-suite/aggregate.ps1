# Reuse bench --one-growth's fan oracle. A1 is edited from 1 to 2 and every
# formula Bk must equal A1+k, before and after saving and reopening.
$AggregateShapes=@('sum','zero','leading-zero','inside','leading-input','split',
    'average','extra-one','averagea','count','max','sumif','indirect','offset','index')
foreach($kind in 'subtotal9','subtotal109','aggregate0','aggregate4','sparse'){
    $AggregateShapes+="$kind-aligned","$kind-below"
}

function Get-ScaleColumn([int]$Index){
    $name=''
    while($Index -gt 0){
        $Index--
        $name=[char](65+($Index%26))+$name
        $Index=[math]::Floor($Index/26)
    }
    return $name
}

function New-AggregateBook($Job){
    $m=[int]$Job.cols
    $n=[int]$Job.rows
    $range='$C$1:$C$'+$m
    $inputCell='$A$1'
    $half=[int][math]::Floor($m/2)
    $parts='$C$1:$C$'+$half+',$C$'+($half+1)+':$C$'+$m
    # Sparse controls keep both copies in the file. Only the reference moves.
    $sparse=$Job.shape -match '-(aligned|below)$'
    if($sparse){
        $below=[math]::Max($m,$n)+1
        $last=$below+$m-1
        $occupied=1,$m,$below,$last
        if($Job.shape.EndsWith('-below')){$range='$C$'+$below+':$C$'+$last}
        $expression=switch ($Job.shape.Split('-')[0]){
            'subtotal9'   {"SUBTOTAL(9,$range)-2+$inputCell"}
            'subtotal109' {"SUBTOTAL(109,$range)-2+$inputCell"}
            'aggregate0'  {"_xlfn.AGGREGATE(9,0,$range)-2+$inputCell"}
            'aggregate4'  {"_xlfn.AGGREGATE(9,4,$range)-2+$inputCell"}
            'sparse'      {"SUM($range)-2+$inputCell"}
        }
    }else{
        $expression=switch -CaseSensitive ($Job.shape){
            'sum'           {"SUM($range)-$m+$inputCell"}
            'zero'          {"SUM($range,0)-$m+$inputCell"}
            'leading-zero'  {"SUM(0,$range)-$m+$inputCell"}
            'inside'        {"SUM($range,$inputCell)-$m"}
            'leading-input' {"SUM($inputCell,$range)-$m"}
            'split'         {"SUM($parts)-$m+$inputCell"}
            'average'       {"AVERAGE($range)-1+$inputCell"}
            'extra-one'     {"AVERAGE($range,1)-1+$inputCell"}
            'averagea'      {"AVERAGEA($range)-1+$inputCell"}
            'count'         {"COUNT($range)-$m+$inputCell"}
            'max'           {"MAX($range)-1+$inputCell"}
            'sumif'         {"SUMIF($range,1)-$m+$inputCell"}
            'indirect'      {'SUM(INDIRECT("C1:C'+$m+'"))-'+$m+'+$A$1'}
            'offset'        {'SUM(OFFSET($C$1,0,0,'+$m+',1))-'+$m+'+$A$1'}
            'index'         {'SUM($C$1:INDEX('+$range+','+$m+'))-'+$m+'+$A$1'}
            default         {throw "Unknown aggregate shape $($Job.shape)"}
        }
    }

    Write-FanBook $Job {
        param($xml)
        $end=if($sparse){$last}else{[math]::Max($m,$n)}
        for($i=1;$i -le $end;$i++){
            $hasValue=if($sparse){$i -in $occupied}else{$i -le $m}
            if(!$hasValue -and $i -gt $n){continue}
            $null=$xml.Append('<row r="'+$i+'">')
            if($i -eq 1){$null=$xml.Append('<c r="A1"><v>1</v></c>')}
            if($i -le $n){$null=$xml.Append('<c r="B'+$i+'"><f>'+$expression+'+ROW()</f></c>')}
            if($hasValue){$null=$xml.Append('<c r="C'+$i+'"><v>1</v></c>')}
            $null=$xml.Append('</row>')
        }
    }
}

function Write-FanBook($Job,[scriptblock]$WriteRows,[string]$DefinedNames='',$ExtraSheets=@(),$SpillTemplate=$null,$TableParts=@()){
    $rel='http://schemas.openxmlformats.org/officeDocument/2006/relationships'
    $ns='http://schemas.openxmlformats.org/spreadsheetml/2006/main'
    function Write-Part($Name,$Content){
        $entry=$zip.CreateEntry($Name)
        $entry.LastWriteTime=[datetimeoffset]'2000-01-01T00:00:00+00:00'
        $writer=[IO.StreamWriter]::new($entry.Open(),[Text.UTF8Encoding]::new($false))
        try {$writer.Write($Content)} finally {$writer.Dispose()}
    }
    function Write-Relationship($Name,$Type,$Target){
        Write-Part $Name ('<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'+
            '<Relationship Id="rId1" Type="'+$rel+'/'+$Type+'" Target="'+$Target+'"/></Relationships>')
    }
    $zip=[IO.Compression.ZipFile]::Open($Job.path,[IO.Compression.ZipArchiveMode]::Create)
    try {
        $types=$sheets=$links=''
        if($SpillTemplate){
            # Use the same dynamic array metadata as Write-SpillBook.
            $source=[IO.Compression.ZipFile]::OpenRead($SpillTemplate)
            try {
                $reader=[IO.StreamReader]::new($source.GetEntry('xl/metadata.xml').Open())
                try {Write-Part 'xl/metadata.xml' $reader.ReadToEnd()} finally {$reader.Dispose()}
            } finally {$source.Dispose()}
            $types='<Override PartName="/xl/metadata.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheetMetadata+xml"/>'
            $links='<Relationship Id="rMeta" Type="'+$rel+'/sheetMetadata" Target="metadata.xml"/>'
        }
        $tableTail=''
        if($TableParts.Count){
            $refs=for($part=1;$part -le $TableParts.Count;$part++){
                Write-Part "xl/tables/table$part.xml" $TableParts[$part-1]
                $types+='<Override PartName="/xl/tables/table'+$part+'.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.table+xml"/>'
                '<Relationship Id="rId'+$part+'" Type="'+$rel+'/table" Target="../tables/table'+$part+'.xml"/>'
            }
            Write-Part 'xl/worksheets/_rels/sheet1.xml.rels' ('<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'+($refs -join '')+'</Relationships>')
            $list=foreach($part in 1..$TableParts.Count){'<tablePart r:id="rId'+$part+'"/>'}
            $tableTail='<tableParts xmlns:r="'+$rel+'" count="'+$TableParts.Count+'">'+($list -join '')+'</tableParts>'
        }
        $id=1
        foreach($tab in $ExtraSheets){
            $id++
            $file="worksheets/sheet$id.xml"
            $types+='<Override PartName="/xl/'+$file+'" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>'
            $sheets+='<sheet name="'+$tab.name+'" sheetId="'+$id+'" r:id="rId'+$id+'"/>'
            $links+='<Relationship Id="rId'+$id+'" Type="'+$rel+'/worksheet" Target="'+$file+'"/>'
            Write-Part "xl/$file" ('<worksheet xmlns="'+$ns+'"><sheetData>'+$tab.data+'</sheetData></worksheet>')
        }
        Write-Part '[Content_Types].xml' ('<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'+
            '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'+
            '<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>'+
            '<Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>'+$types+'</Types>')
        Write-Relationship '_rels/.rels' 'officeDocument' 'xl/workbook.xml'
        Write-Part 'xl/workbook.xml' ('<workbook xmlns="'+$ns+'" xmlns:r="'+$rel+'">'+
            '<sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/>'+$sheets+'</sheets>'+$DefinedNames+'</workbook>')
        Write-Part 'xl/_rels/workbook.xml.rels' ('<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'+
            '<Relationship Id="rId1" Type="'+$rel+'/worksheet" Target="worksheets/sheet1.xml"/>'+$links+'</Relationships>')
        $xml=[Text.StringBuilder]::new('<worksheet xmlns="'+$ns+'"><sheetData>')
        & $WriteRows $xml
        Write-Part 'xl/worksheets/sheet1.xml' $xml.Append('</sheetData>'+$tableTail+'</worksheet>').ToString()
    } finally {$zip.Dispose()}
}

function Read-FanPoint($Job,[string]$Line,$Threads){
    $prefix='dnacalc-growth/1 '
    if(!$Line.StartsWith($prefix)){throw 'Expected one growth result'}
    $r=$Line.Substring($prefix.Length)|ConvertFrom-Json
    # --one-growth also returns exit code zero for a failed correctness check.
    if($r.failed){throw $r.failed}
    if($r.shape -ne 'fan' -or $r.checked -ne $Job.outputs -or $r.rung -ne $Job.outputs -or
        $r.threads -ne $Threads -or $r.edit_cell -ne 'Sheet1!A1'){throw 'Unexpected growth result'}
    $phases=[ordered]@{}
    foreach($phase in 'first','full','edit','save'){
        $seconds=$r.($phase+'_s')
        if($null -eq $seconds){throw "Missing $phase"}
        $phases[$phase]=1e6*$seconds
        if($phase -ne 'save'){$phases[$phase+'_published']=$r.($phase+'_published')}
    }
    # The fan oracle counts checked B cells. Spill cases also publish their C anchors.
    if($Job.levelGrid -or $Job.choices -or $Job.lineScan -or $Job.occupancy -or $Job.fit -or $Job.arrayReach -or $Job.implicit -or $Job.extract -or $Job.records -or $Job.trials -or $Job.textScan -or $Job.calendar -or $Job.sheetRefs -or $Job.areas -or $Job.branches -or $Job.window -or $Job.wave -or $Job.rank -or $Job.interleave -or $Job.span -or $Job.orderStats -or $Job.roles -or $Job.criteria -or $Job.histogram -or $Job.captures -or $Job.footprint -or $Job.carry -or $Job.gather -or $Job.grouping -or $Job.names){
        $expected=if($Job.wave -or $Job.span){2*$Job.outputs}
            elseif($Job.names -and $Job.shape -clike 'trace-*'){$Job.anchors}
            elseif($Job.histogram -or $Job.captures -or $Job.footprint -or $Job.carry -or $Job.gather -or $Job.grouping -or $Job.nameSpill){1}
            elseif($Job.names -and ($Job.shape -in 'split','shared' -or $Job.shape.StartsWith('at'))){$Job.outputs+1}
            elseif($Job.names -and $Job.shape.StartsWith('cells')){$Job.outputs+$Job.cols+1}
            elseif($Job.levelGrid -or $Job.choices -or $Job.lineScan -or $Job.occupancy -or $Job.fit -or $Job.arrayReach -or $Job.implicit -or $Job.extract -or $Job.records -or $Job.trials -or $Job.textScan -or $Job.calendar -or $Job.sheetRefs -or $Job.rank -or $Job.interleave -or $Job.orderStats){$Job.anchors}
            else{$Job.outputs}
        foreach($phase in 'edit','restore','reedit'){
            $seconds=$r.($phase+'_s')
            $sent=$r.($phase+'_dispatch_s')
            if($null -eq $seconds -or $null -eq $sent -or $sent -lt 0 -or $sent -gt $seconds -or
                $r.($phase+'_published') -lt $expected -or
                $r.($phase+'_published') -gt ($expected+[int]$Job.optional)){throw "Invalid edit cycle result for $phase"}
            $phases[$phase]=1e6*$seconds
            $phases[$phase+'_published']=$r.($phase+'_published')
            $phases[$phase+'_dispatch']=1e6*$sent
        }
    }
    if($Job.span -and ($r.first_published -ne (2*$Job.rows+$Job.cols) -or $r.full_published -ne (2*$Job.rows+$Job.cols))){
        throw 'Expected all active and passive formulas in full calculation'
    }
    if($Job.levelGrid -or $Job.occupancy -or $Job.lineScan -or $Job.arrayReach -or $Job.implicit -or $Job.trials){
        $expected+=$Job.helpers
    }
    if(($Job.levelGrid -or $Job.choices -or $Job.lineScan -or $Job.occupancy -or $Job.fit -or $Job.arrayReach -or $Job.implicit -or $Job.extract -or $Job.records -or $Job.trials -or $Job.textScan -or $Job.calendar -or $Job.sheetRefs -or $Job.orderStats -or $Job.names -or $Job.rank -or $Job.interleave) -and ($r.first_published -ne $expected -or $r.full_published -ne $expected)){
        throw 'Unexpected published formula count in full calculation'
    }
    if($Job.wave -and ($r.first_published -ne $expected -or $r.full_published -ne $expected)){
        throw 'Expected two formulas per spill row'
    }
    if(($Job.areas -or $Job.branches -or $Job.window -or $Job.roles -or $Job.criteria -or $Job.lookup -or ($Job.aggregate -and $Job.shape -cin $GapShapes)) -and
        ($r.first_published -ne $Job.outputs -or $r.full_published -ne $Job.outputs -or $r.edit_published -ne $Job.outputs)){
        throw 'Expected one published result per formula per phase'
    }
    if(($Job.histogram -or $Job.captures -or $Job.footprint -or $Job.carry -or $Job.gather -or $Job.grouping -or $Job.unique -or $Job.slice) -and ($r.first_published -ne 1 -or $r.full_published -ne 1 -or $r.edit_published -ne 1)){
        throw 'Expected one published anchor per phase'
    }
    [pscustomobject]@{shape=$Job.shape;rows=$Job.rows;cols=$Job.cols;threads=$r.threads
        open=1e6*$r.open_s;phases=$phases;growth=$r
        peak_private_bytes=$r.peak_private_bytes;peak_ws_bytes=$r.peak_ws_bytes
        before_first_peak_private_bytes=$r.before_first_peak_private_bytes
        after_first_peak_private_bytes=$r.after_first_peak_private_bytes}
}
