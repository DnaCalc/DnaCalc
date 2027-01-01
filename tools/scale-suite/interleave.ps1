# A single calculation chain alternates blocks of changing spill anchors
# with blocks of readers. No spill can ever overlap the data being read.
$InterleaveShapes=foreach($op in 'sum','match','front','index','countif','zero','lookup','xmatch'){
    foreach($size in '1','2','3','4','8','16','32','64','all','free','side','halfway','below'){
        if($size -in 'side','halfway','below'){
            foreach($h in '2','3','4','8','16','32','64','All'){"$op-$size-height$h"}
        }
        foreach($state in '','-fixed','-scalar','-shrink','-local','-remote','-every2','-every4','-every8','-every16','-every32',
            '-pack2','-pack4','-pack8','-resize'){"$op-$size$state"}
    }
}

function New-InterleaveBook($Job,$Template){
    $n=[int]$Job.rows
    $m=[int]$Job.cols
    $op,$size,$state=$Job.shape.Split('-')
    $separate=$Job.outputs -ne $n
    $shift=switch($size){'halfway'{[int][Math]::Floor($n/2)} 'below'{$n} default{0}}
    $height=if($state -eq 'heightAll'){$n}
        elseif($state -like 'height*'){[int]$state.Substring(6)}
        else{1}
    $Job.anchors=$Job.outputs+[int][Math]::Ceiling($n/$height)
    $free=$size -eq 'free'
    $period=if($state -like 'every*'){[int]$state.Substring(5)}else{1}
    $packed=if($state -like 'pack*'){[Math]::Ceiling($n/[int]$state.Substring(4))}else{$n}
    $block=if($separate -or $free -or $size -eq 'all'){$n}else{[int]$size}
    $range='$G$1:$G$'+$m
    if($state -eq 'remote'){$range='Data!'+$range}
    $total=$m*($m+1)/2
    $predicate=switch($op){
        'sum'     {"SUM($range)=$total"}
        'zero'    {"SUM($range,0)=$total"}
        'countif' {"COUNTIF($range,$m)=1"}
        'match'   {"MATCH($m,$range,0)=$m"}
        'front'   {"MATCH(1,$range,0)=1"}
        'index'   {"INDEX($range,$m)=$m"}
        'lookup'  {"VLOOKUP($m,$range,1,0)=$m"}
        'xmatch'  {"_xlfn.XMATCH($m,$range,0)=$m"}
        default   {throw "Unknown reader $op"}
    }
    $changing=switch($state){
        'fixed'  {'2'}
        'scalar' {'1'}
        'shrink' {'3-$A$1'}
        'resize' {'1+$A$1'}
        default  {'$A$1'}
    }
    Write-SpillBook $Job $Template $null {
        param($writer,$inputCell)
        for($i=1;$i -le [Math]::Max([int]$Job.outputs,$m);$i++){
            $writer.Write('<row r="'+$i+'">')
            if($i -eq 1){$writer.Write($inputCell)}
            if($i -le $Job.outputs){
                # The separate cases use a second bank of B cells to check
                # spills. No reader or spill formula references the other.
                $j=if($separate -and $i -gt $n){$i-$n}else{$i}
                $at=$j+$shift
                $width=if(($j-1)%$period -eq 0 -and $j -le $packed){$changing}else{'1'}
                $check=if($state -eq 'resize'){
                    "AND(D$at=C$at,IF($width=2,ISBLANK(E$at),E$at=C$at))"
                }else{"IF($width=1,ISBLANK(D$at),D$at=C$at)"}
                if($separate){
                    $reader=if($i -le $n){'ROW()+IF('+$predicate+',$A$1,0)'}
                        else{"ROW()+IF($check,C$at,0)"}
                    $writer.Write('<c r="B'+$i+'"><f>'+$reader+'</f></c>')
                    if($i -gt $shift -and $i -le $n+$shift -and ($i-$shift-1)%$height -eq 0){
                        $source=$i-$shift
                        $h=[Math]::Min($height,$n-$source+1)
                        $w=if(($source-1)%$period -eq 0 -and $source -le $packed){$changing}else{'1'}
                        $writer.Write('<c r="C'+$i+'" cm="1"><f t="array" ref="C'+$i+'">_xlfn.SEQUENCE('+$h+','+$w+',$A$1,0)</f></c>')
                    }
                }else{
                    # Within a block every C precedes every B. At a boundary
                    # the last B feeds the next C. The zero terms set the order.
                    $prev=$i-1
                    $first=$prev%$block -eq 0
                    $last=[Math]::Min($n,$prev+$block)
                    $beforeC=if(!$prev){'A1'}elseif($first){"B$prev"}else{"C$prev"}
                    $beforeB=if($first){"C$last"}else{"B$prev"}
                    if($free){$beforeC='A1';$beforeB="C$i"}
                    $spill='_xlfn.SEQUENCE(1,'+$width+',$A$1,0)+0*'+$beforeC
                    $reader="ROW()+IF($check,C$i,0)+IF($predicate,0,1000000)+0*$beforeB"
                    $writer.Write('<c r="B'+$i+'"><f>'+$reader+'</f></c>')
                    $writer.Write('<c r="C'+$i+'" cm="1"><f t="array" ref="C'+$i+'">'+$spill+'</f></c>')
                }
            }
            if($i -le $m){$writer.Write('<c r="G'+$i+'"><v>'+$i+'</v></c>')}
            $writer.Write('</row>')
        }
    }
    if($state -in 'local','remote'){Add-InterleaveData $Job.path $m}
}

# Add a second identical copy of G in both two-sheet controls. The only
# change from -local to -remote is the reference in each reader.
function Add-InterleaveData($Path,$Count){
    $zip=[IO.Compression.ZipFile]::Open($Path,[IO.Compression.ZipArchiveMode]::Update)
    try {
        $rel='http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet'
        $parts=@{
            'xl/workbook.xml'=@('</sheets>','<sheet name="Data" sheetId="2" r:id="rIdData"/>')
            'xl/_rels/workbook.xml.rels'=@('</Relationships>',('<Relationship Id="rIdData" Type="'+$rel+'" Target="worksheets/sheet2.xml"/>'))
            '[Content_Types].xml'=@('</Types>','<Override PartName="/xl/worksheets/sheet2.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>')
        }
        foreach($part in $parts.Keys){
            $end,$add=$parts[$part]
            $entry=$zip.GetEntry($part)
            $reader=[IO.StreamReader]::new($entry.Open())
            try {$xml=$reader.ReadToEnd()} finally {$reader.Dispose()}
            if(!$xml.Contains($end)){throw "Missing $end in $part"}
            $entry.Delete()
            $writer=[IO.StreamWriter]::new($zip.CreateEntry($part).Open())
            try {$writer.Write($xml.Replace($end,$add+$end))} finally {$writer.Dispose()}
        }
        $writer=[IO.StreamWriter]::new($zip.CreateEntry('xl/worksheets/sheet2.xml').Open())
        try {
            $writer.Write('<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>')
            for($i=1;$i -le $Count;$i++){
                $writer.Write('<row r="'+$i+'"><c r="G'+$i+'"><v>'+$i+'</v></c></row>')
            }
            $writer.Write('</sheetData></worksheet>')
        } finally {$writer.Dispose()}
    } finally {$zip.Dispose()}
}
