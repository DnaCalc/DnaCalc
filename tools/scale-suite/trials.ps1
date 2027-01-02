. "$PSScriptRoot/isolated.ps1"
# A1 is the change that reaches all results. C holds the input cells
# that Excel's What-If Analysis data tables temporarily substitute.
$TrialStacks='stack','separate','plain','plain-separate','quiet','touch','link'
foreach($count in 1,2,4,8,16,32,64,128,256){
    $TrialStacks+="front$count","back$count"
}
$TrialGrids='column','row','both','copy-column','copy-row','copy-both'
$TrialHelpers='idle','fan','head','tail','total','chain','walk'
$TrialModels=foreach($layout in $TrialGrids){
    foreach($size in 1,8,32,128){
        "$layout-sum$size","$layout-one$size"
    }
}
$TrialShapes=$TrialStacks+$TrialGrids+$TrialHelpers+$TrialModels

function Get-TrialLayout($Shape){
    $Shape -creplace '-(sum|one)[0-9]+$',''
}

function Get-TrialDepth($Shape){
    if($Shape -cmatch '-(sum|one)([0-9]+)$'){return [int]$Matches[2]}
    return 0
}

function Get-ActiveTables($Shape,$Tables){
    if($Shape -eq 'quiet'){return 0}
    if($Shape -eq 'touch'){return 1}
    if($Shape -cmatch '^(front|back)([0-9]+)$'){return [int]$Matches[2]}
    return $Tables
}

function Test-TrialSize($Shape,$N,$M){
    if($Shape -clike 'isolated-*'){Test-IsolatedSize $Shape $N $M;return}
    $depth=Get-TrialDepth $Shape
    $Shape=Get-TrialLayout $Shape
    if((Get-ActiveTables $Shape $M) -gt $M -or [long]$depth*$N -gt 65536 -or $N -lt 4 -or $N -gt 4096 -or $M -lt 1 -or $M -gt 2048 -or
       ($Shape -notin $TrialHelpers -and $N%$M) -or
       ($Shape -in $TrialGrids -and $M -gt 512) -or
       ($Shape -in $TrialStacks -and [long]$N*$M -gt 262144) -or
       ($Shape -in $TrialHelpers -and [long]$N*$M -gt 131072)){
        throw "Invalid trial sizes, $N results and $M inputs for $Shape"
    }
}

function New-TrialBook($Job){
    $n=$Job.rows
    $m=$Job.cols
    $kind=Get-TrialLayout $Job.shape
    $depth=Get-TrialDepth $Job.shape
    $model=if($depth){'UA1'}else{'C1'}
    $grid=$kind -in $TrialGrids
    $stack=$kind -in $TrialStacks
    $tables=if($stack){$m}else{1}
    $active=Get-ActiveTables $kind $tables
    $first=if($kind.StartsWith('back')){$tables-$active}else{0}
    $stop=$first+$active
    $width=if($grid){$m}else{1}
    $height=[int]($n/$tables/$width)
    $mode=$kind.Replace('copy-','')
    $cols=@(foreach($j in 1..$width){Get-ScaleColumn (4+$j)})
    $inputCount=if($stack){$tables}else{2}
    $helpers=if($kind -in $TrialHelpers){$m}else{0}
    $lastRow=[math]::Max([math]::Max($helpers,$n),($height+2)*$tables-1)
    $lastRow=[math]::Max($lastRow,$depth)
    Write-FanBook $Job {
        param($xml)
        for($r=1;$r -le $lastRow;$r++){
            $null=$xml.Append('<row r="'+$r+'">')
            if($r -eq 1){$null=$xml.Append('<c r="A1"><v>1</v></c>')}
            # B reads each result exactly once in row-major order.
            if($r -le $n){
                $row=2+[int][math]::Floor(($r-1)/$width)+2*[int][math]::Floor(($r-1)/$height/$width)
                $address=$cols[($r-1)%$width]+$row
                if($r -le $first*$height -or $r -gt $stop*$height*$width){$address+='+$A$1'}
                $null=$xml.Append('<c r="B'+$r+'"><f>'+$address+'</f></c>')
            }
            if($r -le $inputCount){$null=$xml.Append('<c r="C'+$r+'"><v>0</v></c>')}
            $t=[int][math]::Floor(($r-1)/($height+2))
            $top=1+$t*($height+2)
            $i=$r-$top
            if($t -lt $tables -and $i -le $height){
                $arg=if($kind.EndsWith('separate')){'C'+($t+1)}else{'C1'}
                if(!$i){
                    if($mode -eq 'both'){$null=$xml.Append('<c r="D1"><f>'+$model+'*'+$width+'+C2+$A$1</f></c>')}
                }elseif($mode -eq 'row'){
                    $null=$xml.Append('<c r="D'+$r+'"><f>'+$model+'+$A$1+'+(($i-1)*$width)+'</f></c>')
                }else{
                    $scenario=if($mode -eq 'both'){$i-1}else{$t*$height+($i-1)*$width+1}
                    $null=$xml.Append('<c r="D'+$r+'"><v>'+$scenario+'</v></c>')
                }
                for($j=0;$j -lt $width;$j++){
                    $col=$cols[$j]
                    $null=$xml.Append('<c r="'+$col+$r+'">')
                    if(!$i){
                        if($mode -in 'row','both'){$null=$xml.Append('<v>'+($j+1)+'</v>')}
                        else{
                            $term=switch($kind){
                                'head' {'G1'}
                                {$_ -in 'tail','walk'} {"G$m"}
                                'total' {"SUM(G1:G$m)/$m"}
                                default {if($depth){$model}else{$arg}}
                            }
                            $bias=if($t -lt $first -or $t -ge $stop){'0'}
                                elseif($kind -eq 'link'){'$G$1'}else{'$A$1'}
                            $null=$xml.Append('<f>'+$term+'+'+$bias+'+'+$j+'</f>')
                        }
                    }elseif($kind.StartsWith('plain') -or $kind.StartsWith('copy-')){
                        $expr=switch($mode){
                            'both' {"D1+$width*D$r+"+$col+'1'}
                            'row' {"D$r+"+$col+'1'}
                            default {"$col$top+D$r"}
                        }
                        $null=$xml.Append('<f>'+$expr+'</f>')
                    }else{
                        if($i -eq 1 -and !$j){
                            $ref='E'+$r+':'+$cols[-1]+($top+$height)
                            $attrs=switch($mode){
                                'both' {'dt2D="1" dtr="1" r1="C2" r2="C1"'}
                                'row' {'dtr="1" r1="C1"'}
                                default {'r1="'+$arg+'"'}
                            }
                            $null=$xml.Append('<f t="dataTable" ref="'+$ref+'" '+$attrs+'/>')
                        }
                        # Zero can never pass the output check.
                        $null=$xml.Append('<v>0</v>')
                    }
                    $null=$xml.Append('</c>')
                }
            }
            if($kind -eq 'link' -and $r -eq 1){$null=$xml.Append('<c r="G1"><f>A1+0</f></c>')}
            if($r -le $helpers){
                $cell=if($kind -eq 'idle'){'C2'}
                    elseif($kind -in 'chain','walk' -and $r -gt 1){'G'+($r-1)}
                    else{'C1'}
                $null=$xml.Append('<c r="G'+$r+'"><f>'+$cell+'+0</f></c>')
            }
            # UA and UB are past even the widest allowed grid.
            if($r -le $depth){
                if($r -eq 1){
                    $shared=if($Job.shape -match '-sum'){"SUM(UB1:UB$depth)/$depth"}else{'UB1'}
                    $null=$xml.Append('<c r="UA1"><f>'+$shared+'</f></c>')
                }
                $null=$xml.Append('<c r="UB'+$r+'"><f>C1+0</f></c>')
            }
            $null=$xml.Append('</row>')
        }
    }
}
