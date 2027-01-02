# N aligned readers from B2 down. M trailing rows are never selected.
function Test-ImplicitShape($Shape){
    if($Shape -cnotmatch '^(point|this|field|legacy|abs|at|marked|index|name|column|anchor|hash)-(live|head|tail|inside|outside|last|pad|cold|values|blank|spill)-(left|right|other)(-(trim|table|minus|extra|over|under|u[1-9][0-9]{0,3}))?(-(via(0|[1-9][0-9]{0,3})|chain[1-9][0-9]{0,2}))?$'){
        throw "Unknown implicit intersection shape $Shape"
    }
    $op,$sourceMode,$place,$suffix=($Shape -replace '-(via|chain)[0-9]+$','').Split('-')
    if(($op -in 'anchor','hash' -and $sourceMode -ne 'spill') -or
       ($op -eq 'column' -and $place -eq 'left') -or
       ($suffix -and $op -in 'column','anchor','hash') -or
       ($op -in 'this','field' -and $suffix -ne 'table') -or
       ($op -eq 'point' -and $suffix -and $suffix -ne 'table') -or
       ($suffix -in 'table','minus','extra','over','under' -and ($place -ne 'right' -or $sourceMode -in 'blank','spill')) -or
       ($op -eq 'name' -and $suffix -match '^u[0-9]') -or
       ($place -eq 'other' -and $sourceMode -eq 'spill')){
        throw "Unsupported implicit intersection combination $Shape"
    }
}

function Test-ImplicitSize($Shape,$N,$M){
    $op,$sourceMode,$place,$suffix=($Shape -replace '-(via|chain)[0-9]+$','').Split('-')
    $work=if($Shape -match '-via([0-9]+)$'){[int]$Matches[1]}else{0}
    $depth=if($Shape -match '-chain([0-9]+)$'){[int]$Matches[1]}else{0}
    if($depth -gt 128 -or $N*$depth -gt 16384 -or
       $work -gt 4096 -or $N*$work -gt 1048576 -or $N -lt 4 -or $N -gt 4096 -or $M -lt 1 -or $M -gt 16384 -or
       [long]$N*($N+$M) -gt 8388608 -or ($op -eq 'marked' -and $N -gt 1024) -or
       ($suffix -match '^u[0-9]' -and [int]$suffix.Substring(1) -gt [math]::Min($N,$M+1))){
        throw "Invalid implicit intersection sizes, $N readers and $M extra rows"
    }
}

function Set-ImplicitCounts($Job){
    $sourceMode=$Job.shape.Split('-')[1]
    $n=$Job.rows
    $m=$Job.cols
    $Job.outputs=$n+1
    $Job.anchors=$Job.outputs+$(switch($sourceMode){
        'live' {$n+$m}
        'head' {$n}
        {$_ -in 'tail','pad'} {$m}
        {$_ -in 'inside','outside','last','spill'} {1}
        default {0}
    })
    $Job.helpers=switch($sourceMode){
        'head' {$m}
        'tail' {$n}
        'cold' {$n+$m}
        default {0}
    }
    if($Job.shape -match '-(via|chain)[0-9]+$'){
        $depth=if($Job.shape -match '-chain([0-9]+)$'){[int]$Matches[1]}else{1}
        $changed=switch($sourceMode){
            {$_ -in 'live','head','spill'} {$n}
            'inside' {1}
            default {0}
        }
        $Job.anchors+=$depth*$changed
        $Job.helpers+=$depth*($n-$changed)
        # A reader of a larger range can be invalidated even if its selected cell did not change.
        if($sourceMode -in 'tail','pad','inside','outside','last'){$Job.optional=$depth*($n-$changed)}
    }
}

function New-ImplicitBook($Job,$Template){
    $op,$sourceMode,$place,$suffix=($Job.shape -replace '-(via|chain)[0-9]+$','').Split('-')
    $n=$Job.rows
    $m=$Job.cols
    $end=$n+$m+1
    $limit=switch($suffix){'trim' {$n+1} 'over' {$end+1} 'under' {$end-1} default {$end}}
    $tableParts=@()
    if($suffix -in 'table','minus','extra','over','under'){
        $bottom=switch($suffix){'minus' {$end-1} 'extra' {$end+1} default {$end}}
        $tableParts=@('<table xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" id="1" name="Ledger" displayName="Ledger" ref="C1:C'+$bottom+
            '" totalsRowShown="0"><tableColumns count="1"><tableColumn id="1" name="Amount"/></tableColumns></table>')
    }
    $distinct=if($suffix -match '^u[0-9]'){[int]$suffix.Substring(1)}else{1}
    $left=$place -eq 'left'
    $other=$place -eq 'other'
    $col=if($left){'A'}else{'C'}
    $sheet=if($other){'Data!'}else{''}
    $key=if($other){'Sheet1!$A$1'}else{'$A$1'}
    $prefix=$sheet+'$'+$col
    $start=$prefix+'$2'
    $base=$start+':$'+$col+'$'
    $names=''
    if($op -eq 'name'){
        $where=if($other){''}else{'Sheet1!'}
        $names='<definedNames><definedName name="AlignedRows">'+$where+$base+$limit+'</definedName></definedNames>'
    }
    $marked=$op -eq 'marked'
    $metadata=if($marked -or $sourceMode -eq 'spill'){$Template}
    $add=if($sourceMode -in 'live','head','spill'){'+0'}else{'+$A$1'}
    $via=$Job.shape -match '-(via|chain)[0-9]+$'
    $depth=if($Job.shape -match '-chain([0-9]+)$'){[int]$Matches[1]}else{1}
    $letters=@(foreach($j in 1..$depth){Get-ScaleColumn ($j+3)})
    $work=if($Job.shape -match '-via([0-9]+)$'){[int]$Matches[1]}else{0}
    $extra=if($work){'+SUM(_xlfn.SEQUENCE('+$work+'))-'+[int]($work*($work+1)/2)}else{''}
    $changedRow=switch($sourceMode){'inside' {$n+1} 'outside' {$n+2} 'last' {$end} default {0}}
    function Get-ImplicitSourceCell($r){
        $within=$r -le $n+1
        $cell=$col+$r
        switch($sourceMode){
            'spill' {
                if($r -eq 2){'<c r="'+$cell+'" cm="1"><f t="array" ref="'+$cell+'">_xlfn.SEQUENCE('+($n+$m)+',1,2+$A$1)</f></c>'}
                else{''}
            }
            {$_ -in 'blank','values' -or ($changedRow -and $r -ne $changedRow) -or ($_ -eq 'pad' -and $within)} {'<c r="'+$cell+'"><v>'+$r+'</v></c>'}
            default {
                $hot=$r -eq $changedRow -or $sourceMode -eq 'live' -or ($sourceMode -eq 'head' -and $within) -or ($sourceMode -in 'tail','pad' -and !$within)
                $expr=if($hot){'ROW()+'+$key}else{'ROW()'}
                '<c r="'+$cell+'"><f>'+$expr+'</f></c>'
            }
        }
    }
    $tabs=@()
    $last=if($sourceMode -in 'spill','blank'){$n+1}else{$end}
    if($other){
        $data=[Text.StringBuilder]::new()
        for($r=2;$r -le $last;$r++){
            $null=$data.Append('<row r="'+$r+'">'+(Get-ImplicitSourceCell $r)+'</row>')
        }
        $tabs=@(@{name='Data';data=$data.ToString()})
    }
    Write-FanBook $Job {
        param($xml)
        $null=$xml.Append('<row r="1"><c r="A1"><v>1</v></c><c r="B1"><f>1+$A$1</f></c><c r="C1" t="inlineStr"><is><t>Amount</t></is></c></row>')
        for($r=2;$r -le $last;$r++){
            $row='<row r="'+$r+'">'
            $within=$r -le $n+1
            if(!$other){$src=Get-ImplicitSourceCell $r}
            if(!$within -and $other){continue}
            $null=$xml.Append($row)
            if($left){$null=$xml.Append($src)}
            if($within){
                $range=$base+($limit-(($r-2)%$distinct))
                $read=switch($op){
                    'point'  {$prefix+$r}
                    'this'   {'Ledger[[#This Row],[Amount]]'}
                    'field'  {'Ledger[Amount]'}
                    'legacy' {$range}
                    'abs'    {"ABS($range)"}
                    {$_ -in 'at','marked'} {"_xlfn.SINGLE($range)"}
                    'index'  {"INDEX($range,ROW()-1)"}
                    'name'   {'AlignedRows'}
                    'column' {$prefix+':$'+$col}
                    'anchor' {"_xlfn.SINGLE(_xlfn.ANCHORARRAY($start))"}
                    'hash'   {"INDEX(_xlfn.ANCHORARRAY($start),ROW()-1)"}
                }
                $target=if($via){'D'+$r}else{'B'+$r}
                $tag=if($marked){' cm="1"><f t="array" ref="'+$target+'">'}else{'><f>'}
                $offset=if($r -eq $changedRow){'+0'}else{$add}
                if($via){
                    $null=$xml.Append('<c r="B'+$r+'"><f>'+$letters[-1]+$r+'-'+($depth-1)+$offset+'</f></c>')
                    $offset='+0'+$extra
                }
                $reader='<c r="'+$target+'"'+$tag+$read+$offset+'</f></c>'
                if(!$via){$null=$xml.Append($reader)}
            }
            if(!$other -and !$left){$null=$xml.Append($src)}
            if($via -and $within){
                $null=$xml.Append($reader)
                for($j=1;$j -lt $depth;$j++){
                    $null=$xml.Append('<c r="'+$letters[$j]+$r+'"><f>'+$letters[$j-1]+$r+'+1</f></c>')
                }
            }
            $null=$xml.Append('</row>')
        }
    } $names $tabs $metadata $tableParts
}
