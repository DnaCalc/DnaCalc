# The selected links always form acyclic chains. Only their discovery changes.
function Test-LinkShape($Shape){
    if($Shape -cnotmatch '^link-(direct|indirect|address|offset|anchor|hint|decoy|unused|same|marked|beside|wake|sleep|skip|route|switch)-(up|down|flip|back)(-stride)?(-(one|first|last|every)[1-9][0-9]{0,3})?(-pad[1-9][0-9]{0,3})?$'){
        throw "Unknown link shape $Shape"
    }
}

function Get-LinkPadding($Shape){
    if($Shape -match '-pad([0-9]+)$'){return [int]$Matches[1]}
    return 0
}

function Test-LinkDepth($Shape,$Depth,$Chains){
    if([long]$Depth*$Chains+(Get-LinkPadding $Shape) -gt 16384){
        throw 'Link count exceeds 16384'
    }
    if($Shape -match '-(one|first|last|every)([0-9]+)(?:-|$)' -and [int]$Matches[2] -ge $Depth){
        throw 'Link position must be below depth'
    }
}

function New-LinkBook($Job){
    $depth=[int]$Job.rows
    $chains=[int]$Job.cols
    $step=if($Job.shape.Contains('-stride')){$chains}else{1}
    $prefix,$method,$direction=$Job.shape.Split('-')
    $which='all'
    if($Job.shape -match '-(one|first|last|every)([0-9]+)(?:-|$)'){
        $which=$Matches[1]
        $k=[int]$Matches[2]
    }
    # Position one is the link nearest the source, whichever end that is.
    function Get-LinkTerm($Position,$Row,$Delta){
        if(!$Position){return 'ROW()+$A$1'}
        $target=$Row-$Delta
        $cell="B$target"
        $active=switch($which){
            'one'   {$Position -eq $k}
            'first' {$Position -le $k}
            'last'  {$Position -ge $depth-$k}
            'every' {$Position%$k -eq 0}
            default {$true}
        }
        $text='INDIRECT("'+$cell+'")'
        $read=if(!$active){$cell}else{
            switch($method){
                'direct'   {$cell}
                'indirect' {$text}
                'address'  {"INDIRECT(ADDRESS($target,2))"}
                'offset'   {'OFFSET($A$1,'+($target-1)+',1)'}
                'anchor'   {"OFFSET($cell,0,0)"}
                'hint'     {'IF($A$1=3,'+$cell+','+$text+')'}
                'decoy'    {'IF($A$1=3,C'+$target+','+$text+')'}
                'unused'   {'IF($A$1=3,'+$text+','+$cell+')'}
                {$_ -in 'marked','beside'} {
                    $off=if($method -eq 'marked'){$cell}else{"C$target"}
                    'IF($A$1=3,'+$off+',IF($A$1=1,'+$target+'+$A$1,'+$text+'))'
                }
                'wake'     {'IF($A$1=1,'+$target+'+$A$1,'+$text+')'}
                'sleep'    {'IF($A$1=2,'+$target+'+$A$1,'+$text+')'}
                'skip'     {'IF($A$1=1,'+$target+'+$A$1,'+$cell+')'}
                'route'    {'INDIRECT(IF($A$1=1,"A1","'+$cell+'"))+IF($A$1=1,'+$target+',0)'}
                'switch'   {'OFFSET($A$1,IF($A$1=1,0,'+($target-1)+'),$A$1-1)+IF($A$1=1,'+$target+',0)'}
                'same'     {'IF($A$1=3,'+$cell+','+$cell+')'}
            }
        }
        "$read+($Delta)"
    }
    Write-FanBook $Job {
        param($xml)
        for($i=1;$i -le $depth*$chains;$i++){
            $pos=if($step -gt 1){[int][math]::Floor(($i-1)/$chains)}else{($i-1)%$depth}
            if($direction -ne 'up'){$down=Get-LinkTerm $pos $i $step}
            if($direction -ne 'down'){$up=Get-LinkTerm ($depth-1-$pos) $i (-$step)}
            $formula=switch($direction){
                'up'   {$up}
                'down' {$down}
                'flip' {'IF($A$1=1,'+$down+','+$up+')'}
                'back' {'IF($A$1=2,'+$down+','+$up+')'}
            }
            $null=$xml.Append('<row r="'+$i+'">')
            if($i -eq 1){$null=$xml.Append('<c r="A1"><v>1</v></c>')}
            $null=$xml.Append('<c r="B'+$i+'"><f>'+$formula+'</f></c></row>')
        }
        # Independent readers of A1. No chain formula can refer to them.
        for($i=$depth*$chains+1;$i -le $Job.outputs;$i++){
            $null=$xml.Append('<row r="'+$i+'"><c r="B'+$i+'"><f>ROW()+$A$1</f></c></row>')
        }
    }
}
