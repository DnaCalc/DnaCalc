# The formula cells in every range stay in B. All extra columns are empty.
function Test-PaddedWindow($Shape){
    if($Shape -cmatch '^pad-blank-[1-9][0-9]{0,3}-(from|down|extra)[1-9][0-9]{0,3}$'){return}
    if($Shape -cnotmatch '^pad-(rows|skip|first|last|blank|split)-[1-9][0-9]{0,3}(-end)?(-back|-fixed)?$'){
        throw "Unknown padded window $Shape"
    }
}

function Test-PaddedWindowSize($Shape,$N,$M){
    $width=[int]$Shape.Split('-')[2]
    if($N -gt $M -or $width -gt 4096 -or
        ($Shape -match '-from([0-9]+)$' -and [int]$Matches[1] -lt 3) -or
        ($width -eq 1 -and $Shape.StartsWith('pad-split-'))){
        throw "Invalid padded window $Shape for $N readers and $M seeds"
    }
}

function New-PaddedWindowBook($Job){
    $n=[int]$Job.rows
    $m=[int]$Job.cols
    $kind=$Job.shape
    $op=$kind.Split('-')[1]
    $width=[int]$kind.Split('-')[2]
    $start=if($kind -match '-from([0-9]+)$'){[int]$Matches[1]}elseif($op -eq 'blank'){3}else{2}
    $down=if($kind -match '-down([0-9]+)$'){[int]$Matches[1]}else{0}
    $extra=if($kind -match '-extra([0-9]+)$'){[int]$Matches[1]}else{0}
    $left=Get-ScaleColumn $start
    $right=Get-ScaleColumn ($start+$width-1)
    $base='$A$1+ROW()'
    Write-FanBook $Job {
        param($xml)
        for($i=1;$i -le $m+$n;$i++){
            $formula=$base
            if($i -gt $m){
                $j=$i-$m
                $len=if($kind.EndsWith('-fixed')){$m}
                    elseif($kind.EndsWith('-back')){$m-$j+1}
                    else{$m-$n+$j}
                $top=if($kind.Contains('-end')){$m-$len+1}else{1}
                $top+=$down
                $len+=$extra
                $bottom=$top+$len-1
                $range="$left$top`:$right$bottom"
                $formula=switch($op){
                    'skip'  {"$base+IF(0,SUM($range),0)"}
                    'first' {"INDEX($range,1,1)+$($i-$top)"}
                    'last'  {"INDEX($range,$len,1)+$($i-$bottom)"}
                    'split' {"$base+ROWS(B$top`:B$bottom)+ROWS(C$top`:$right$bottom)-$($len*2)"}
                    default {"$base+ROWS($range)-$len"}
                }
            }
            $null=$xml.Append('<row r="'+$i+'">')
            if($i -eq 1){$null=$xml.Append('<c r="A1"><v>1</v></c>')}
            $null=$xml.Append('<c r="B'+$i+'"><f>'+$formula+'</f></c></row>')
        }
    }
}
