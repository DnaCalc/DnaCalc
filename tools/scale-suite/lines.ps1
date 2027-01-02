. "$PSScriptRoot/list-scan.ps1"
. "$PSScriptRoot/facts.ps1"
# N disjoint lines of length M. The checked column B contains
# the result on each line minus its closed form, plus row and A1.
function Test-LineScanShape($Shape){
    if($Shape -clike 'list-*'){Test-ListScanShape $Shape;return}
    if($Shape -clike 'fact-*'){Test-FactShape $Shape;return}
    if($Shape -cmatch '^chain-(dyn|one|plain)-k[1-9][0-9]{0,2}(-s[1-9][0-9]{0,2})?(-verify)?$'){return}
    if($Shape -cmatch '^probe-(dyn|one|plain|cse)-(above-r[1-9][0-9]{0,4}|lower-x[1-9][0-9]{0,4})(-verify)?$'){return}
    if($Shape -cmatch '^probe-(dyn|one|plain|cse)-(left|above|across|below|diag|lower|wall|far|bottom|away|remote)(-k[1-9][0-9]{0,2})?(-verify)?$'){return}
    if($Shape -cmatch '^(row|col)-(hash|range|live|bounded)-(detached|anchor|corner|check)(-cells)?(-away)?$'){return}
    if($Shape -cmatch '^(row|col)-(hash|range|live|bounded)-(sum|max|count|first|last|size|skip)(-array)?-away$'){return}
    if($Shape -cnotmatch '^(row|col)-(hash|range|live|bounded|inline|head|tail|blank)-(sum|max|count|first|last|size|skip)(-array)?$'){
        throw "Unknown line shape $Shape"
    }
}

function Test-LineScanSize($Shape,$N,$M){
    if($Shape -clike 'list-*'){Test-ListScanSize $Shape $N $M;return}
    if($Shape -clike 'fact-*'){Test-FactSize $Shape $N $M;return}
    if($Shape.StartsWith('chain-')){
        $chainLength=Get-LineCount $Shape
        if($chainLength -gt 128 -or $N -lt 4 -or $N -gt 4096 -or $M -lt 1 -or $M -gt 262144 -or
            ($Shape -match '-s([0-9]+)' -and [int]$Matches[1] -gt $chainLength)){throw 'Invalid chain dimensions'}
        return
    }
    if($Shape.StartsWith('probe-')){
        if($Shape -match '-r([0-9]+)' -and [int]$Matches[1] -gt 65536){throw 'Invalid probe row'}
        if($Shape -match '-x([0-9]+)' -and ([int]$Matches[1] -lt 3 -or [int]$Matches[1] -gt 16384 -or $M -gt 16382)){
            throw 'Invalid probe column or horizontal length'
        }
        $k=Get-LineCount $Shape
        if($N -lt 4 -or $N -gt 4096 -or $M -lt 1 -or $M -gt 262144 -or $k -gt 256 -or $M*$k -gt 262144 -or
            ($k -gt 1 -and $Shape -match '-(left|lower|far|remote|bottom|below)(-|$)')){
            throw "Invalid probe dimensions for $Shape"
        }
        return
    }
    if($Shape.Contains('-detached') -and $Shape -match '-(live|bounded)-'){throw 'Detached needs a static source'}
    $limit=if($Shape -match '-(head|tail|blank)-' -and !$Shape.EndsWith('-array')){16777216}else{262144}
    if($N -lt 4 -or $N -gt 8192 -or $M -lt 1 -or $M -gt 8192 -or $N*$M -gt $limit){
        throw "Line sizes require N=4..8192, M=1..8192 and N*M <= $limit"
    }
}

function New-LineScanBook($Job,$Template){
    if($Job.shape -clike 'list-*'){New-ListScanBook $Job $Template;return}
    if($Job.shape -clike 'fact-*'){New-FactBook $Job $Template;return}
    $n=[int]$Job.rows
    $m=[int]$Job.cols
    if($Job.shape.StartsWith('chain-')){New-LineChain $Job $Template;return}
    if($Job.shape.StartsWith('probe-')){New-LineProbe $Job $Template;return}
    $axis,$origin,$op,$mode=$Job.shape.Split('-')
    $row=$axis -eq 'row'
    $h,$w=if($row){$n,$m}else{$m,$n}
    $away=$Job.shape.EndsWith('-away')
    $cells=$Job.shape.Contains('-cells')
    $prefix=if($away){'Data!'}else{''}
    $seq="_xlfn.SEQUENCE($n)"
    $live=$origin -in 'live','bounded'
    $producer=$origin -in 'live','bounded','hash','range'
    $start=if($live){'$A$1'}else{'1'}
    $seed=if($away -and $live){'Sheet1!$A$1'}else{$start}
    $matrix="_xlfn.SEQUENCE($h,$w,$seed)"
    $corner=(Get-ScaleColumn (2+$w))+$h
    $inputRange=switch($origin){
        'inline' {$matrix}
        {$_ -in 'hash','live'} {'_xlfn.ANCHORARRAY('+$prefix+'C1)'}
        default {$prefix+'C1:'+$corner}
    }
    if($mode -eq 'array'){$inputRange+='+0'}

    $line='_xlpm.line'
    $step=if($row){1}else{$n}
    $stride=if($row){$m}else{1}
    $first="(($seq-1)*$stride+$start)"
    $last="($first+$(($m-1)*$step))"
    $sum="($m*$first+$([long]$m*($m-1)*$step/2))"
    $count=$m
    if($origin -in 'head','tail','blank'){
        $sum=if($origin -eq 'blank'){'0'}else{$seq}
        $first=if($origin -eq 'head' -or $m -eq 1){$sum}else{'0'}
        $last=if($origin -eq 'tail' -or $m -eq 1){$sum}else{'0'}
        $count=if($mode -eq 'array'){$m}else{[int]($origin -ne 'blank')}
    }
    if($op -in 'anchor','corner','check','detached'){
        $offset=switch($op){
            'detached' {''}
            'anchor'   {"+$($prefix)C1-($start)"}
            'corner'   {"+$prefix$corner-($start+$($n*$m-1))"}
            'check'    {"+INDEX($inputRange,$h,$w)-($start+$($n*$m-1))"}
        }
        $base=if($cells){'ROW()'}else{$seq}
        $formula=$base+'+$A$1'+$offset
    }else{
        $expr,$expected=switch($op){
            'sum'   {"SUM($line)",$sum}
            'max'   {"MAX($line)",$(if($origin -in 'head','tail','blank'){$sum}else{$last})}
            'count' {"COUNT($line)",$count}
            'first' {"INDEX($line,1,1)",$first}
            'last'  {$(if($row){"INDEX($line,1,$m)"}else{"INDEX($line,$m,1)"}),$last}
            'size'  {$(if($row){"COLUMNS($line)"}else{"ROWS($line)"}),$m}
            'skip'  {'1',1}
        }
        $fn="_xlfn.LAMBDA($line,$expr)"
        $scan=if($row){"_xlfn.BYROW($inputRange,$fn)"}else{"TRANSPOSE(_xlfn.BYCOL($inputRange,$fn))"}
        $formula="$scan-($expected)+$seq+"+'$A$1'
    }
    $tabs=@()
    $src='<c r="C1" cm="1"><f t="array" ref="C1">'+$matrix+'</f></c>'
    if($away){$tabs=@(@{name='Data';data=('<row r="1">'+$src+'</row>')})}
    Write-FanBook $Job {
        param($xml)
        $null=$xml.Append('<row r="1"><c r="A1"><v>1</v></c>')
        if($cells){$null=$xml.Append('<c r="B1"><f>'+$formula+'</f></c>')}
        else{$null=$xml.Append('<c r="B1" cm="1"><f t="array" ref="B1">'+$formula+'</f></c>')}
        if($producer -and !$away){$null=$xml.Append($src)}
        if($cells){
            for($i=2;$i -le $n;$i++){
                $null=$xml.Append('</row><row r="'+$i+'"><c r="B'+$i+'"><f>'+$formula+'</f></c>')
            }
        }
        if($origin -in 'head','tail'){
            $at=if($origin -eq 'head'){1}else{$m}
            $r=1
            for($i=1;$i -le $n;$i++){
                $next,$c=if($row){$i,(2+$at)}else{$at,(2+$i)}
                if($next -ne $r){
                    $r=$next
                    $null=$xml.Append('</row><row r="'+$r+'">')
                }
                $null=$xml.Append('<c r="'+(Get-ScaleColumn $c)+$r+'"><v>'+$i+'</v></c>')
            }
        }
        $null=$xml.Append('</row>')
    } '' $tabs $Template
}

# The B cells read a single changing cell, normally D2. Move a
# constant spill relative to it, optionally reading its final item.
function Get-LineCount($Shape){
    if($Shape -match '-k([0-9]+)'){return [int]$Matches[1]}
    return 1
}

function New-LineProbe($Job,$Template){
    $n=[int]$Job.rows
    $m=[int]$Job.cols
    $k=Get-LineCount $Job.shape
    $tag,$kind,$site=$Job.shape.Split('-')
    $r,$c=switch($site){
        'left'   {2,3}
        'above'  {1,5}
        'across' {2,5}
        'below'  {3,4}
        'diag'   {3,5}
        'lower'  {3,3}
        'wall'   {2,6}
        'far'    {2,16384}
        'bottom' {50000,4}
        'away'   {2,5}
        'remote' {50000,16384}
    }
    $away=$site -eq 'away'
    $dr=if($Job.shape -match '-r([0-9]+)'){[int]$Matches[1]}else{2}
    $wide=$Job.shape -match '-x([0-9]+)'
    $dc=if($wide){Get-ScaleColumn ([int]$Matches[1])}else{'D'}
    $ref=$dc+$dr
    $attributes=switch($kind){
        'plain' {'><f>'}
        'cse'   {'><f t="array" ref="'+$ref+'">'}
        default {' cm="1"><f t="array" ref="'+$ref+'">'}
    }
    $body=if($kind -eq 'dyn'){'_xlfn.SEQUENCE(1,1,$A$1)'}else{'$A$1+0'}
    $driver='<c r="'+$ref+'"'+$attributes+$body+'</f></c>'
    $dims=if($wide){"1,$m"}else{"$m"}
    $block=for($j=0;$j -lt $k;$j++){
        $address=(Get-ScaleColumn ($c+$j))+$r
        '<c r="'+$address+'" cm="1"><f t="array" ref="'+$address+'">_xlfn.SEQUENCE('+$dims+')</f></c>'
    }
    $payload=$block -join ''
    $tabs=@()
    if($away){$tabs=@(@{name='Data';data=('<row r="2">'+$payload+'</row>')})}
    $check=''
    if($Job.shape.EndsWith('-verify')){
        $prefix=if($away){'Data!'}else{''}
        $end=if($wide){(Get-ScaleColumn ($c+$m-1))+$r}else{(Get-ScaleColumn ($c+$k-1))+($r+$m-1)}
        $check="+$prefix$end-$m"
    }
    Write-FanBook $Job {
        param($xml)
        for($i=1;$i -le $n;$i++){
            $null=$xml.Append('<row r="'+$i+'">')
            if($i -eq 1){$null=$xml.Append('<c r="A1"><v>1</v></c>')}
            $null=$xml.Append('<c r="B'+$i+'"><f>ROW()+$'+$dc+'$'+$dr)
            if($i -eq 1){$null=$xml.Append($check)}
            $null=$xml.Append('</f></c>')
            if($i -eq $dr -and $c -gt 4){$null=$xml.Append($driver)}
            if($i -eq 2 -and $site -eq 'wall'){$null=$xml.Append('<c r="E2"><v>0</v></c>')}
            if(!$away -and $i -eq $r){$null=$xml.Append($payload)}
            if($i -eq $dr -and $c -le 4){$null=$xml.Append($driver)}
            $null=$xml.Append('</row>')
        }
        if($dr -gt $n){$null=$xml.Append('<row r="'+$dr+'">'+$driver+'</row>')}
        if($r -gt $n){$null=$xml.Append('<row r="'+$r+'">'+$payload+'</row>')}
    } '' $tabs $Template
}

# The driver sits H columns right of C. H two-cell spills step
# left one column per row. A short step breaks the connection.
function New-LineChain($Job,$Template){
    $n=[int]$Job.rows
    $m=[int]$Job.cols
    $chainLength=Get-LineCount $Job.shape
    $cut=if($Job.shape -match '-s([0-9]+)'){[int]$Matches[1]}else{0}
    $last=$chainLength+3
    $dc=Get-ScaleColumn (3+$chainLength)
    $kind=$Job.shape.Split('-')[1]
    $attr=if($kind -eq 'plain'){'><f>'}else{' cm="1"><f t="array" ref="'+$dc+'2">'}
    $body=if($kind -eq 'dyn'){'_xlfn.SEQUENCE(1,1,$A$1)'}else{'$A$1+0'}
    Write-FanBook $Job {
        param($xml)
        for($i=1;$i -le [math]::Max($last,$n);$i++){
            $null=$xml.Append('<row r="'+$i+'">')
            if($i -eq 1){$null=$xml.Append('<c r="A1"><v>1</v></c>')}
            if($i -le $n){
                $null=$xml.Append('<c r="B'+$i+'"><f>ROW()+$'+$dc+'$2')
                if($i -eq 1 -and $Job.shape.EndsWith('-verify')){
                    $null=$xml.Append('+C'+($last+$m-1)+'-'+$m)
                }
                $null=$xml.Append('</f></c>')
            }
            if($i -eq 2){$null=$xml.Append('<c r="'+$dc+'2"'+$attr+$body+'</f></c>')}
            if($i -ge 3 -and $i -le $last){
                if($i -eq $last){
                    $address='C'+$last
                    $dims="$m"
                }else{
                    $address=(Get-ScaleColumn (3+$chainLength-($i-2)))+$i
                    $dims=if($i-2 -eq $cut){'1,1'}else{'1,2'}
                }
                $null=$xml.Append('<c r="'+$address+'" cm="1"><f t="array" ref="'+$address+'">_xlfn.SEQUENCE('+$dims+')</f></c>')
            }
            $null=$xml.Append('</row>')
        }
    } '' @() $Template
}
