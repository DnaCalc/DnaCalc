# Keep the same formula text and inputs across all encodings of a reader.
$RoleShapes=foreach($method in 'sum','fixed','point','countif','sumif','max','average','match','head','binary','sequence','single','twice','reverse','jump','lead','back'){
    foreach($layout in 'plain','marked','legacy','one','quarter','half','tail'){
        "$method-$layout"
    }
}

function New-RoleBook($Job,$Template){
    $n=$Job.rows
    $m=$Job.cols
    $method,$layout,$keys=$Job.shape.Split('-')
    $unique=if($keys){[int]$keys.Substring(1)}else{$m}
    $a='$A$1:$A$'+$m
    $c='$C$1:$C$'+$m
    # The index probes use distinct keys. All other tables end with a single 2.
    $distinct=$method -in 'single','twice','reverse','jump','lead','back'
    $seek='MATCH(IF($A$1=1,1,'+$m+'),'+$c+',0)'
    $back='MATCH(IF($A$1=1,'+$m+',1),'+$c+',0)'
    $expr=switch($method){
        'sum'     {"SUM($a)-$($m-1)"}
        'fixed'   {"SUM($c)-$($m+1)"+'+$A$1'}
        'point'   {'$A$1'}
        'sequence' {"SUM($a)-$m+_xlfn.SEQUENCE(1)"}
        'jump'    {"MATCH(1,$c,0)+($seek-1)/$($m-1)"}
        'lead'    {"($seek-1)/$($m-1)+MATCH(1,$c,0)"}
        'back'    {"MATCH(1,$c,0)+($m-$back)/$($m-1)"}
        'single'  {"MATCH($m,$c,0)-$m"+'+$A$1'}
        'twice'   {"MATCH(1,$c,0)+MATCH($m,$c,0)-$($m+1)"+'+$A$1'}
        'reverse' {"MATCH($m,$c,0)+MATCH(1,$c,0)-$($m+1)"+'+$A$1'}
        'countif' {"COUNTIF($a,2)+1"}
        'sumif'   {"SUMIF($a,2)/2+1"}
        'max'     {"MAX($a)"}
        'average' {"ROUND(AVERAGE($a)*$m,0)-$($m-1)"}
        'match'   {"MATCH(2,$c,0)-$m"+'+$A$1'}
        'head'    {"MATCH(1,$c,0)-1"+'+$A$1'}
        'binary'  {"MATCH(2,$c,1)-$m"+'+$A$1'}
    }
    Write-SpillBook $Job $Template $null {
        param($writer,$anchor)
        for($i=1;$i -le [math]::Max($n,$m);$i++){
            $writer.Write('<row r="'+$i+'">')
            if($i -eq 1){$writer.Write($anchor)}
            elseif($i -le $m){$writer.Write('<c r="A'+$i+'"><v>1</v></c>')}
            if($i -le $n){
                $array=$layout -in 'marked','legacy' -or ($layout -eq 'one' -and $i -eq 1) -or
                    ($layout -eq 'quarter' -and 4*$i -le $n) -or ($layout -eq 'half' -and 2*$i -le $n) -or
                    ($layout -eq 'tail' -and 2*$i -gt $n)
                $writer.Write('<c r="B'+$i+'"')
                if($array -and $layout -ne 'legacy'){$writer.Write(' cm="1"')}
                if($array){$writer.Write('><f t="array" ref="B'+$i+'">')}else{$writer.Write('><f>')}
                $writer.Write($expr+'+ROW()</f></c>')
            }
            if($i -le $m){
                $value=if($distinct){
                    if($i -eq $m -or $i -lt $unique){$i}else{1}
                }elseif($i -eq $m){2}else{1}
                $writer.Write('<c r="C'+$i+'"><v>'+$value+'</v></c>')
            }
            $writer.Write('</row>')
        }
    }
}
