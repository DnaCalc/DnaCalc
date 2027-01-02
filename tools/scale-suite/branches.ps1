. "$PSScriptRoot/links.ps1"

# The branches can point in opposite directions. At every tested input
# the selected references form chains with no circular evaluation.
$BranchShapes=foreach($kind in 'line','guard','loop','ring','flip','flat','pair','split'){
    foreach($direction in 'down','up'){
        "$kind-$direction"
        "$kind-$direction-stride"
    }
}

function New-BranchBook($Job){
    if($Job.shape -clike 'link-*'){New-LinkBook $Job;return}
    if($Job.shape -cin $JoinShapes){New-JoinBook $Job;return}
    $depth=[int]$Job.rows
    $chains=[int]$Job.cols
    $kind,$direction,$layout=$Job.shape.Split('-')
    $step=if($layout -eq 'stride'){$chains}else{1}
    $sign=if($direction -eq 'up'){-1}else{1}
    $step*=$sign
    $seed='ROW()+$A$1'
    Write-FanBook $Job {
        param($xml)
        for($i=1;$i -le $Job.outputs;$i++){
            $pos=if($layout -eq 'stride'){[math]::Floor(($i-1)/$chains)}else{($i-1)%$depth}
            if($sign -lt 0){$pos=$depth-1-$pos}
            $previous=if($pos -eq 0){$seed}else{"B$($i-$step)+($step)"}
            $next=if($pos -eq $depth-1){$seed}else{"B$($i+$step)-($step)"}
            $formula=switch($kind){
                'line'  {$previous}
                'guard' {'IF($A$1=3,'+$seed+','+$previous+')'}
                'loop'  {'IF($A$1=3,'+$next+','+$previous+')'}
                'flip'  {'IF($A$1=2,'+$next+','+$previous+')'}
                'flat'  {'IF($A$1=3,'+$next+','+$seed+')'}
                'ring'  {
                    if($pos -eq 0){'IF($A$1=3,B'+($i+($depth-1)*$step)+','+$seed+')'}
                    else{$previous}
                }
                'pair'  {
                    $other=if($pos%2 -eq 0){$next}else{$seed}
                    'IF($A$1=3,'+$other+','+$previous+')'
                }
                'split' {
                    $other=if($pos -eq [math]::Floor($depth/2)-1){$seed}else{$next}
                    'IF($A$1=3,'+$other+','+$previous+')'
                }
            }
            $null=$xml.Append('<row r="'+$i+'">')
            if($i -eq 1){$null=$xml.Append('<c r="A1"><v>1</v></c>')}
            $null=$xml.Append('<c r="B'+$i+'"><f>'+$formula+'</f></c></row>')
        }
    }
}

# In these shapes Depth counts source formulas. Chains counts summaries.
$JoinShapes=foreach($op in 'sum','max','first','last','count','point','size','average'){
    foreach($position in 'before','after'){
        foreach($link in 'open','all','one','edge','star','forward','backward','straight','reverse','early','late','even','switch','switchback','switchopen'){
            "$op-$position-$link"
            if($link -in 'forward','straight','backward','reverse'){
                "$op-$position-$link-plain"
            }
            if($link -eq 'forward'){
                foreach($style in 'constant','iferror','choose','indirect','mid','end','span','span1','span2','span4','span8','span16','span32','span64'){
                    "$op-$position-$link-$style"
                }
            }
        }
    }
}

function New-JoinBook($Job){
    $d=$Job.rows
    $n=$Job.cols
    $op,$position,$link,$style=$Job.shape.Split('-')
    $top=if($position -eq 'before'){1}else{$d+1}
    $from=if($position -eq 'before'){$n+1}else{1}
    $end=$from+$d-1
    $branch=if($style -eq 'mid'){$from+[int][math]::Floor($d/2)}elseif($style -eq 'end'){$end}else{$from}
    $band="B${from}:B$end"
    $feedback="SUM(B${top}:B$($top+$n-1))"
    $span=$style -like 'span*'
    if($span -and $style -ne 'span'){$feedback="SUM(B${top}:B$($top+[int]$style.Substring(4)-1))"}
    $total=[long]($from+$end)*$d/2
    $result=switch($op){
        'sum'     {"SUM($band)-$total-$($d-1)*"+'$A$1+ROW()'}
        'average' {"AVERAGE($band)-($from+$end)/2+ROW()"}
        'max'     {"MAX($band)-$end+ROW()"}
        'first'   {"INDEX($band,1)-$from+ROW()"}
        'last'    {"INDEX($band,$d)-$end+ROW()"}
        'point'   {"B$end-$end+ROW()"}
        'count'   {"ROW()+2-COUNTIF($band,$($from+1))"}
        'size'    {"ROWS($band)-$d+ROW()"+'+$A$1'}
    }
    Write-FanBook $Job {
        param($xml)
        for($i=1;$i -le $Job.outputs;$i++){
            if($i -ge $from -and $i -le $end){
                $unused=switch($link){
                    'open' {'0'}
                    'all'  {$feedback}
                    'one'  {if($i -eq $from){$feedback}else{'0'}}
                    'edge' {if($i -eq $end){$feedback}else{'0'}}
                    'star' {"B$top"}
                    'early' {if(2*($i-$from) -lt $d){"B$top"}else{'0'}}
                    'late'  {if(2*($i-$from) -ge $d){"B$top"}else{'0'}}
                    'even'  {if(($i-$from)%2){"B$top"}else{'0'}}
                    'forward'  {if($i -ne $branch){'0'}elseif($span){$feedback}else{"B$top"}}
                    'backward' {if($i -eq $end){"B$top"}else{'0'}}
                    default {'0'}
                }
                $selected=if($link -in 'forward','straight' -and $i -gt $from){"B$($i-1)+1"}
                    elseif($link -in 'backward','reverse' -and $i -lt $end){"B$($i+1)-1"}
                    else{'ROW()+$A$1'}
                $formula=if($link -in 'switch','switchback','switchopen'){
                    # Only the first source can mention the summary. Neither input selects it.
                    $fallback=if($link -eq 'switchopen'){'0'}else{"B$top"}
                    $down=if($i -eq $from){'IF($A$1=3,'+$fallback+',ROW()+$A$1)'}else{"B$($i-1)+1"}
                    $up=if($i -eq $end){'ROW()+$A$1'}else{"B$($i+1)-1"}
                    $trigger=if($link -eq 'switchback'){1}else{2}
                    'IF($A$1='+$trigger+','+$up+','+$down+')'
                }elseif(($style -eq 'plain' -or $span) -and $selected -ne 'ROW()+$A$1'){$selected}
                elseif($i -eq $branch -and $style -eq 'constant'){"IF(0,$unused,$selected)"}
                elseif($i -eq $branch -and $style -eq 'iferror'){"IFERROR($selected,$unused)"}
                elseif($i -eq $branch -and $style -eq 'choose'){"CHOOSE(1,$selected,$unused)"}
                elseif($i -eq $branch -and $style -eq 'indirect'){'IF($A$1=3,INDIRECT("'+$unused+'"),'+$selected+')'}
                else{'IF($A$1=3,'+$unused+','+$selected+')'}
            }else{$formula=$result}
            $null=$xml.Append('<row r="'+$i+'">')
            if($i -eq 1){$null=$xml.Append('<c r="A1"><v>1</v></c>')}
            $null=$xml.Append('<c r="B'+$i+'"><f>'+$formula+'</f></c></row>')
        }
    }
}
