# N probes on H, separate from M What-If results in E.
function Test-IsolatedShape($Shape){
    if($Shape -cmatch '^isolated-(audit|length|vacant|total|off|pulse|reverse|swap)-(empty|other|numbers|spill)-(plain|tables|[kt][1-9][0-9]{0,2})$'){return}
    if($Shape -cnotmatch '^isolated-(kind|text|blank|value|sum|count|bare|by|map)-(empty|numbers|spill)-(plain|tables|[kt][1-9][0-9]{0,2})$'){
        throw "Invalid isolated shape $Shape"
    }
}

function Get-IsolatedTables($Shape,$M){
    if($Shape.EndsWith('-tables')){return $M}
    if($Shape -match '-(?:k|t)([0-9]+)$'){return [int]$Matches[1]}
    return 0
}

function Get-IsolatedHeaders($Shape,$M){
    if($Shape -match '-t([0-9]+)$'){return [int]$Matches[1]}
    return $M
}

function Get-IsolatedRows($Shape,$N){
    if($Shape -match '-(audit|length|vacant|total|off|pulse|reverse|swap)-'){return 4}
    return $N
}

function Test-IsolatedSize($Shape,[int]$N,[int]$M){
    Test-IsolatedShape $Shape
    if($N -lt 4 -or $N -gt 262144 -or $M -lt 1 -or $M -gt 512 -or
       $M%(Get-IsolatedHeaders $Shape $M) -or (Get-IsolatedTables $Shape $M) -gt $M -or
       ($N -gt 65536 -and ((Get-IsolatedRows $Shape $N) -ne 4 -or $Shape -match '-(numbers|spill)-')) -or
       ($Shape -match '-(map|by)-' -and $N -gt 16384)){
        throw "Invalid isolated sizes for $Shape with $N probes and $M trial results"
    }
}

function New-IsolatedBook($Job,$Template){
    $n=[int]$Job.rows
    $m=[int]$Job.cols
    Test-IsolatedSize $Job.shape $n $m
    $family,$op,$data,$layout=$Job.shape.Split('-')
    $tables=Get-IsolatedTables $Job.shape $m
    $headers=Get-IsolatedHeaders $Job.shape $m
    $height=[int]($m/$headers)
    $stride=$height+2
    $rows=Get-IsolatedRows $Job.shape $n
    $seq="_xlfn.SEQUENCE($n)"
    $area="H1:H$n"
    if($data -eq 'other'){$area='Elsewhere!'+$area}
    $missing=[int]($data -in 'empty','other')
    $flag=if($data -eq 'spill'){"IF($seq=1,1,0)"}else{'0'}
    $want=switch($data){'spill' {'('+$seq+'+$A$1)'} 'numbers' {$seq} default {'0'}}
    $total=switch($data){'spill' {'('+([long]$n*($n+1)/2)+'+'+$n+'*$A$1)'} 'numbers' {[long]$n*($n+1)/2} default {0}}
    $audit="SUM(--_xlfn.ISFORMULA($area))-"+[int]($data -eq 'spill')
    $vacant="SUM(--ISBLANK($area))-"+($n*$missing)
    $term=switch($op){
        'audit'   {$audit}
        'vacant'  {$vacant}
        'length'  {"SUM(_xlfn.IFNA(LEN(_xlfn.FORMULATEXT($area)),0))-"+([int]($data -eq 'spill')*("=SEQUENCE($n,1,1+"+'$A$1)').Length)}
        'total'   {"SUM($area)-$total"}
        'off'     {'0'}
        'pulse'   {'IF($A$1=1,'+$audit+',0)'}
        'reverse' {'IF($A$1=2,'+$audit+',0)'}
        'swap'    {'IF($A$1=1,'+$audit+','+$vacant+')'}
        'kind'  {"IF(_xlfn.ISFORMULA($area),1,0)-$flag"}
        'text'  {"_xlfn.IFNA(LEN(_xlfn.FORMULATEXT($area)),0)-$flag*"+("=SEQUENCE($n,1,1+"+'$A$1)').Length}
        'blank' {"IF(ISBLANK($area),1,0)-$missing"}
        'value' {"$area-$want"}
        'sum'   {"SUM($area)-$total"}
        'count' {"COUNT($area)-"+($n*(1-$missing))}
        'bare'  {'0'}
        'by'    {"_xlfn.BYROW($area,_xlfn.LAMBDA(_xlpm.line,IF(_xlfn.ISFORMULA(_xlpm.line),1,0)))-$flag"}
        'map'   {"_xlfn.MAP($seq,_xlfn.LAMBDA(_xlpm.idx,INDEX($area,_xlpm.idx)+0))-$want"}
    }
    $expr="_xlfn.SEQUENCE($rows)"+'+('+$term+')+$A$1'
    Write-FanBook $Job {
        param($xml)
        $stop=[Math]::Max($rows+$m,$stride*$headers-1)
        if($data -eq 'numbers'){$stop=[Math]::Max($stop,$n)}
        for($i=1;$i -le $stop;$i++){
            if($data -ne 'numbers' -and $i -gt $stride*$headers -and $i -le $rows){continue}
            $null=$xml.Append('<row r="'+$i+'">')
            if($i -eq 1){$null=$xml.Append('<c r="A1"><v>1</v></c><c r="B1" cm="1"><f t="array" ref="B1">'+$expr+'</f></c>')}
            if($i -gt $rows -and $i -le $rows+$m){
                $r=1+$i-$rows+2*[int][Math]::Floor(($i-$rows-1)/$height)
                $null=$xml.Append('<c r="B'+$i+'"><f>E'+$r+'+'+$rows+'+$A$1</f></c>')
            }
            if($i -le $m){$null=$xml.Append('<c r="C'+$i+'"><v>0</v></c>')}
            if($i -le $stride*$headers){
                $j=[int][Math]::Ceiling($i/$stride)
                $top=1+($j-1)*$stride
                $offset=$i-$top
                if(!$offset){
                    $null=$xml.Append('<c r="E'+$i+'"><f>C'+$j+'+0</f></c>')
                }elseif($offset -le $height){
                    $trial=($j-1)*$height+$offset
                    $null=$xml.Append('<c r="D'+$i+'"><v>'+$trial+'</v></c><c r="E'+$i+'">')
                    if($j -le $tables){
                        if($offset -eq 1){
                            $null=$xml.Append('<f t="dataTable" ref="E'+$i+':E'+($top+$height)+'" r1="C'+$j+'"/>')
                        }
                        $null=$xml.Append('<v>0</v>')
                    }else{
                        $null=$xml.Append('<f>E'+($i-1)+'+D'+$i+'</f>')
                    }
                    $null=$xml.Append('</c>')
                }
            }
            if($data -eq 'numbers' -and $i -le $n){$null=$xml.Append('<c r="H'+$i+'"><v>'+$i+'</v></c>')}
            if($data -eq 'spill' -and $i -eq 1){$null=$xml.Append('<c r="H1" cm="1"><f t="array" ref="H1">_xlfn.SEQUENCE('+$n+',1,1+$A$1)</f></c>')}
            $null=$xml.Append('</row>')
        }
    } '' @(@{name='Elsewhere';data=''}) $Template
}
