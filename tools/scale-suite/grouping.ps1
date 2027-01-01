# Swap the first occurrence of ID 1 with a later key. Keep the extra
# rows identical and give them all ID 1. Every sum is exactly its ID.
$GroupingShapes=foreach($op in 'sum','text','max','pair','prefix','pivot','across','unique'){
    foreach($pos in 'first','second','quarter','half','last'){"$op-$pos"}
    if($op -in 'sum','text','pivot'){"$op-switch"}
    if($op -in 'sum','pivot','across'){"$op-toggle"}
}

function New-GroupingBook($Job,$Template){
    $n=[int]$Job.rows
    $extra=[int]$Job.cols
    $op,$pos=$Job.shape.Split('-')
    $changing=$pos -eq 'switch'
    $toggle=$pos -eq 'toggle'
    $length=$n+$extra+[int]$changing
    $at=switch($pos){
        'second'  {2}
        'quarter' {[Math]::Ceiling($n/4)}
        'half'    {[Math]::Ceiling($n/2)}
        'last'    {$n}
        default   {1}
    }
    $key="C1:C$length"
    $constant="D1:D$length"
    $values="E1:E$length"
    $filter=if($changing){',F1:F'+$length+'&lt;&gt;$A$1'}
        elseif($toggle){',F1:F'+$length+'&lt;=$A$1'}
        else{''}
    $agg=if($op -eq 'max'){'_xleta.MAX'}else{'_xleta.SUM'}
    $expr=switch($op){
        'unique' {"_xlfn._xlws.SORT(_xlfn.UNIQUE($key))"}
        'pair'   {"INDEX(_xlfn.GROUPBY(C1:D$length,$values,$agg,0,0,1),0,3)"}
        'prefix' {"INDEX(_xlfn.GROUPBY(C1:D$length,$values,$agg,0,0,2),0,3)"}
        'pivot'  {"INDEX(_xlfn.DROP(_xlfn.PIVOTBY($key,$constant,$values,$agg,0,0,1,0,1$filter),1),0,2)"}
        'across' {"TRANSPOSE(_xlfn.DROP(_xlfn.PIVOTBY($constant,$key,$values,$agg,0,0,1,0,1$filter),1,1))"}
        default  {"INDEX(_xlfn.GROUPBY($key,$values,$agg,0,0,1$filter),0,2)"}
    }
    if($changing){
        # Switching to the later occurrence adds 10000 to the first total.
        $expr+='-($A$1-1)*10000*(_xlfn.SEQUENCE('+$n+')=1)'
    }
    if($toggle){
        # A1=2 admits all extra rows. The first total must grow by exactly $extra.
        $expr+='-($A$1-1)*'+$extra+'*(_xlfn.SEQUENCE('+$n+')=1)'
    }
    Write-SpillBook $Job $Template $expr {
        param($writer,$anchor)
        for($i=1;$i -le $length;$i++){
            $id=if($i -eq 1){$at}elseif($i -eq $at -or $i -gt $n){1}else{$i}
            $flag=0
            $value=$id
            if($toggle){$flag=if($i -le $n){1}else{2}}
            elseif($id -eq 1 -and $op -ne 'max'){
                if($i -le $n){
                    $value=1-$extra
                    if($changing){$flag=2}
                }elseif($changing -and $i -eq $n+1){
                    $flag=1
                    $value=10001-$extra
                }
            }
            $writer.Write('<row r="'+$i+'">')
            if($i -eq 1){$writer.Write($anchor)}
            if($op -eq 'text'){
                $label='item'+([int]$id).ToString('D5',[Globalization.CultureInfo]::InvariantCulture)
                $writer.Write('<c r="C'+$i+'" t="inlineStr"><is><t>'+$label+'</t></is></c>')
            }else{
                $left=if($op -eq 'prefix'){1}else{$id}
                $writer.Write('<c r="C'+$i+'"><v>'+$left+'</v></c>')
            }
            $right=if($op -eq 'prefix'){$id}else{1}
            $writer.Write('<c r="D'+$i+'"><v>'+$right+'</v></c><c r="E'+$i+'"><v>'+$value+'</v></c>')
            if($changing -or $toggle){$writer.Write('<c r="F'+$i+'"><v>'+$flag+'</v></c>')}
            $writer.Write('</row>')
        }
    }
}
