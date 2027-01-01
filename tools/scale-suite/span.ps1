# Each B reads a single active formula. The F formulas read an entirely
# separate band of sevens, either before or after the active formulas.
$SpanShapes=foreach($axis in 'row','col'){
    foreach($kind in 'sum','rect','point','skip','size','same','plain','quarter','half','group4','group16','fixed','switch','single','stable','offset'){
        "$axis-$kind"
        if($kind -in 'sum','rect','fixed','switch','single','stable','offset'){"$axis-$kind-after"}
    }
}

function New-SpanBook($Job){
    $n=[int]$Job.rows
    $p=[int]$Job.cols
    $axis,$method,$side=$Job.shape.Split('-')
    $vertical=$axis -eq 'col'
    $top=[Math]::Max($n,$p)
    $offset=$top+$p
    $activeCol=Get-ScaleColumn ($p+7)
    $band=if($vertical){6}else{$top}
    if($side -eq 'after'){$band+=if($vertical){$p+1}else{$p+$n}}
    # Test one volatile formula as well as a whole column of them.
    $fixed='IF(INDIRECT(IF($A$1=1,"A1","A1"))+0=$A$1,$A$1,0)'
    $changing='IF(INDIRECT(IF($A$1=1,"A1","A2"))+0=IF($A$1=1,1,0),$A$1,0)'
    $signal=switch($method){
        'fixed'  {$fixed}
        'switch' {$changing}
        default  {'$A$1'}
    }
    $first=switch($method){
        'single' {$changing}
        'stable' {$fixed}
        'offset' {'IF(OFFSET($A$1,0,0)=$A$1,$A$1,0)'}
        default  {$signal}
    }
    $data=[Text.StringBuilder]::new()
    if($vertical){
        for($c=7;$c -le (2*$p+7);$c++){
            $letter=Get-ScaleColumn $c
            if($c -eq $p+7){$null=$data.Append('<c r="'+$letter+'1"><f>'+$first+'+1</f></c>')}
            else{$null=$data.Append('<c r="'+$letter+'1"><v>7</v></c>')}
        }
    }
    Write-FanBook $Job {
        param($xml)
        for($i=1;$i -le $top;$i++){
            $null=$xml.Append('<row r="'+$i+'">')
            if($i -eq 1){$null=$xml.Append('<c r="A1"><v>1</v></c>')}
            if($i -le $n){
                $source=if($vertical){"$activeCol$i"}else{"D$($offset+$i)"}
                $read=if($i -eq $n){"IF(COUNTIF(F1:F$p,7)=$p,$source,0)"}else{$source}
                $null=$xml.Append('<c r="B'+$i+'"><f>'+$read+'</f></c>')
            }
            if($i -le $p){
                $at=switch($method){
                    'same'    {$band+1}
                    'group4'  {$band+1+[Math]::Floor(($i-1)/4)}
                    'group16' {$band+1+[Math]::Floor(($i-1)/16)}
                    default   {$band+$i}
                }
                if(($method -eq 'quarter' -and 4*$i -gt $p) -or ($method -eq 'half' -and 2*$i -gt $p)){
                    $at+=if($vertical){$p+1}else{$p+$n}
                }
                if($vertical){
                    $line=Get-ScaleColumn $at
                    $box="${line}1:${line}1048576"
                    $value="${line}1"
                    $measure='COLUMNS'
                }else{
                    $line=$at
                    $box="A${line}:XFD$line"
                    $value="G$line"
                    $measure='ROWS'
                }
                $span="${line}:$line"
                $report=switch($method){
                    'point' {"SUM($value)"}
                    'rect'  {"SUM($box)"}
                    'skip'  {"IF(FALSE,SUM($span),7)"}
                    'size'  {"7*$measure($span)"}
                    'plain' {'1+2+4'}
                    default {"SUM($span)"}
                }
                $null=$xml.Append('<c r="F'+$i+'"><f>'+$report+'</f></c>')
            }
            if($vertical -and $i -eq 1){$null=$xml.Append($data.ToString())}
            elseif($vertical -and $i -le $n){$null=$xml.Append('<c r="'+$activeCol+$i+'"><f>'+$signal+'+'+$i+'</f></c>')}
            $null=$xml.Append('</row>')
        }
        if(!$vertical){
            for($r=$top+1;$r -le $offset+$n+$p;$r++){
                $null=$xml.Append('<row r="'+$r+'">')
                if($r -gt $offset -and $r -le $offset+$n){
                    $inputFormula=if($r -eq $offset+1){$first}else{$signal}
                    $null=$xml.Append('<c r="D'+$r+'"><f>'+$inputFormula+'+'+($r-$offset)+'</f></c>')
                }else{$null=$xml.Append('<c r="G'+$r+'"><v>7</v></c>')}
                $null=$xml.Append('</row>')
            }
        }
    }
}
