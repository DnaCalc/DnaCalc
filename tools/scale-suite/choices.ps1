# Select among M alternatives at N positions. Each result must be its row plus A1.
function Test-ChoicesShape($Shape){
    if($Shape -cmatch '^(choose|switch|index|map|cells)-(first|last|edge|cycle|scalar)$'){return}
    if($Shape -cmatch '^choose-(first|last|edge|cycle|scalar)-(shared|inline)$'){return}
    if($Shape -cmatch '^(choose|switch|if|iferror|ifna)-(first|last|edge|skip|scalar|literal|row|horizontal|one|ref|computed|zero|missing|col|wrapped|value|total|point|cell|matrix|p[1-9][0-9]{0,4})-sum[1-9][0-9]{0,5}$'){return}
    throw "Unknown choice shape $Shape"
}

function Test-ChoicesSize($Shape,$N,$M){
    $limit=if($Shape.StartsWith('switch-')){127}elseif($Shape.StartsWith('if')){2}else{254}
    if($N -lt 4 -or $N -gt 65536 -or $M -lt 2 -or $M -gt $limit -or $N*$M -gt 4194304){
        throw "Choice sizes require N=4..65536, M=2..$limit and N*M <= 4194304"
    }
    if($Shape -match '-p([0-9]+)-' -and [int]$Matches[1] -gt 65536){throw 'Too many selectors'}
    if($Shape -match '-sum([0-9]+)$' -and [int]$Matches[1] -gt 262144){throw 'Too many terms in the last choice'}
    if($Shape -match '-(inline|shared)$' -and $N*$M -gt 1048576){throw 'Too many array elements'}
    if($Shape -match '^(cells|map)-' -and ($N -gt 4096 -or $N*$M -gt 65536)){throw 'Too many scalar choices'}
}

function New-ChoicesBook($Job,$Template){
    $n=[int]$Job.rows
    $m=[int]$Job.cols
    $method,$mode,$kind=$Job.shape.Split('-')
    $seq="_xlfn.SEQUENCE($n)"
    $pos=switch($method){
        'cells' {'ROW()'}
        'map'   {'_xlpm.idx'}
        default {$seq}
    }
    $edge='IF($A$1=1,1,'+$m+')'
    # The single-value and pH probes sum the selection before adding
    # it to the output. This keeps the output length independent of H.
    $sumSelection=$mode -notin 'first','last','cycle','edge','scalar','skip'
    $width=1
    $q=switch($mode){
        'skip'    {'1'}
        'value'   {'1'}
        'total'   {'SUM(_xlfn.SEQUENCE(1))'}
        'cell'    {'0*$A$1+1'}
        'literal' {'{1}'}
        'point'   {'INDEX(_xlfn.SEQUENCE(2),1,1)'}
        'matrix'  {'INDEX(_xlfn.SEQUENCE(2,2),1,1)'}
        'horizontal' {'INDEX(_xlfn.SEQUENCE(1,2),1)'}
        'one'     {'INDEX(_xlfn.SEQUENCE(1),1)'}
        'ref'     {'0*INDEX($A$1:$A$2,1)+1'}
        'computed' {'INDEX(0*$A$1:$A$2+1,1)'}
        'row'     {'INDEX(_xlfn.SEQUENCE(2),1)'}
        'zero'    {'INDEX(_xlfn.SEQUENCE(2),1,0)'}
        'missing' {'INDEX(_xlfn.SEQUENCE(2),1,)'}
        'col'     {'INDEX(_xlfn.SEQUENCE(1,2),0,1)'}
        'wrapped' {'SUM(INDEX(_xlfn.SEQUENCE(2),1))'}
        {$_ -match '^p[0-9]+$'} {
            $width=[int]$mode.Substring(1)
            "_xlfn.SEQUENCE($width,1,1,0)"
        }
        'scalar' {$edge}
        'first'  {"0*$pos+1"}
        'last'   {"0*$pos+$m"}
        'edge'   {"0*$pos+$edge"}
        'cycle'  {"MOD($pos+"+'$A$1-2,'+$m+')+1'}
    }
    $arms=[string[]](1..$m)
    if($kind -match '^sum([0-9]+)$'){
        # Make the last arm expensive without changing its result.
        $k=[long]$Matches[1]
        $arms[-1]="SUM(_xlfn.SEQUENCE($k))-$($k*($k+1)/2)+$m"
    }
    if($kind -in 'shared','inline'){
        $arm=if($kind -eq 'shared'){'_xlpm.vec'}else{$seq}
        $arms=@($arm)*$m
    }
    $picked=switch($method){
        'index' {"INDEX(_xlfn.SEQUENCE($m),$q)"}
        'switch' {
            $cases=for($i=1;$i -le $m;$i++){"$i,$($arms[$i-1])"}
            "_xlfn.SWITCH($q,"+($cases -join ',')+')'
        }
        'if'      {"IF($q=1,1,$($arms[-1]))"}
        'iferror' {"IFERROR(IF($q=1,1,NA()),$($arms[-1]))"}
        'ifna'    {"_xlfn.IFNA(IF($q=1,1,NA()),$($arms[-1]))"}
        default   {"CHOOSE($q,"+($arms -join ',')+')'}
    }
    $expr=if($kind -eq 'shared'){"_xlfn.LET(_xlpm.vec,$seq,$picked)+"+'$A$1'}
        elseif($sumSelection){"$pos+SUM($picked)-$width+"+'$A$1'}
        elseif($kind -eq 'inline'){$picked+'+$A$1'}
        else{"$pos+$picked-($q)+"+'$A$1'}
    if($method -eq 'map'){$expr="_xlfn.MAP($seq,_xlfn.LAMBDA(_xlpm.idx,$expr))"}

    $cells=$method -eq 'cells'
    $metadata=if(!$cells){$Template}
    Write-FanBook $Job {
        param($xml)
        $null=$xml.Append('<row r="1"><c r="A1"><v>1</v></c>')
        if($cells){
            for($i=1;$i -le $n;$i++){
                if($i -gt 1){$null=$xml.Append('<row r="'+$i+'">')}
                $null=$xml.Append('<c r="B'+$i+'"><f>'+$expr+'</f></c></row>')
            }
        }else{
            $null=$xml.Append('<c r="B1" cm="1"><f t="array" ref="B1">'+$expr+'</f></c></row>')
        }
    } '' @() $metadata
}
