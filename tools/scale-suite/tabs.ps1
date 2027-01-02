# Sheet1 holds the edit and readers. Data sheet i starts with i in A1.
$TabShapes=foreach($style in 'short','front','tail'){
    foreach($method in 'direct','ref','text','indirect'){
        foreach($where in 'first','last','middle','switch','cycle','back'){
            "$method-$where-$style"
            if($where -ne 'cycle'){"shared-$method-$where-$style"}
        }
    }
    foreach($method in 'text','indirect','length'){
        foreach($where in 'first','last','switch','back','cycle'){
            "map-$method-$where-$style"
            if($where -ne 'cycle'){"once-$method-$where-$style"}
        }
    }
    foreach($method in 'sum','sheets'){
        foreach($where in 'all','early','late'){
            "$method-$where-$style"
            "shared-$method-$where-$style"
        }
    }
    foreach($kind in 'sum-start','sum-finish','sum-parallel','sum-chain','sum-reverse','direct-live','indirect-live'){
        "$kind-$style"
        "shared-$kind-$style"
    }
    "map-indirect-live-$style"
    "once-indirect-live-$style"
    "local-$style"
    "total-$style"
    "absent-$style"
}

# These cases keep the requested caption fixed while the data sheets
# move or the other captions change. Only one sheet supplies a value.
foreach($kind in 'direct','indirect','map-indirect','text','map-text','ref'){
    foreach($variant in 'others','early','late','alone'){
        $TabShapes+="$kind-last-$variant"
    }
}
foreach($kind in 'direct','indirect','map-indirect'){
    foreach($at in 1,2,4,8,16,32,48,64,80,96,112,128){
        $TabShapes+="$kind-last-tail-at$at"
    }
}

function New-TabBook($Job,$Template){
    $m=$Job.cols
    $n=$Job.rows
    $shared=$Job.shape.StartsWith('shared-')
    $map=$Job.shape.StartsWith('map-')
    $spill=$map -or $Job.shape.StartsWith('once-')
    $tokens=($Job.shape -replace '^(shared|map|once)-','').Split('-')
    $method=$tokens[0]
    $where=$tokens[1]
    $move=$tokens[-1] -match '^at([0-9]+)$'
    if($move){$position=[int]$Matches[1]}
    $style=if($move){'tail'}else{$tokens[-1]}
    $units=foreach($i in 1..($m+1)){
        $digits=$i.ToString('D3')
        $format=if($style -eq 'others') {if($i -eq $m){'tail'}else{'front'}}
            elseif($style -eq 'alone'){if($i -eq $m){'front'}else{'tail'}}
            elseif($i -eq $m -and $style -in 'early','late'){'tail'}
            else{$style}
        $caption=switch($format){
            'short' {"D_$digits"}
            'front' {"D_${digits}_Company_Expense_Report"}
            'early' {"D_Company_${digits}_Expense_Report"}
            'late'  {"D_Company_Expense_${digits}_Report"}
            'tail'  {"D_Company_Expense_Report_$digits"}
        }
        @{name=$caption;data='<row r="1"><c r="A1"><v>'+$i+'</v></c></row>'}
    }
    # Make the source values depend on the edit. Catalog lookups still use
    # the same sheet order. The output has no direct path back to Sheet1!A1.
    if($where -in 'start','finish','live','parallel','chain','reverse'){
        for($i=1;$i -le $m;$i++){
            if($where -eq 'start' -and $i -ne 1){continue}
            if($where -in 'finish','live' -and $i -ne $m){continue}
            $source=if($where -eq 'chain' -and $i -gt 1){$units[$i-2].name+'!A1+1'}
                elseif($where -eq 'reverse' -and $i -lt $m){$units[$i].name+'!A1-1'}
                else{'Sheet1!$A$1+'+($i-1)}
            $units[$i-1].data='<row r="1"><c r="A1"><f>'+$source+'</f></c></row>'
        }
    }
    $x='$A$1'
    function Get-TabExpression($row){
        if($method -eq 'local'){return $x}
        if($method -eq 'total'){return "_xlfn.SHEETS()-$($m+1)+$x"}
        if($method -eq 'absent'){
            return 'ERROR.TYPE(_xlfn.SHEET("'+$units[$m].name+'"))-7+'+$x
        }
        if($method -in 'sum','sheets'){
            $lo=if($where -eq 'late'){$m-1}else{1}
            $hi=if($where -eq 'early'){2}else{$m}
            $span=$units[$lo-1].name+':'+$units[$hi-1].name+'!$A$1'
            $count=$hi-$lo+1
            if($method -eq 'sheets'){return "_xlfn.SHEETS($span)-$count+$x"}
            if($where -in 'start','finish'){return "SUM($span)-$($m*($m+1)/2-1)"}
            if($where -in 'parallel','chain','reverse'){return "SUM($span)/$m-$($m-1)/2"}
            return "SUM($span)-$(($lo+$hi)*$count/2)+$x"
        }
        $a=switch($where){
            'middle' {[int][math]::Ceiling($m/2)}
            'cycle' {1+($row-1)%$m}
            {$_ -in 'back','last','live'} {$m}
            default {1}
        }
        $b=if($where -eq 'switch'){$m}elseif($where -eq 'back'){1}else{$a}
        $p=$units[$a-1].name
        $q=$units[$b-1].name
        $choose=if($a -eq $b){"$a"}else{"IF($x=1,$a,$b)"}
        $name=if($a -eq $b){'"'+$p+'"'}else{'IF('+$x+'=1,"'+$p+'","'+$q+'")'}
        if($map -and $where -eq 'cycle'){
            $choose='(MOD(_xlpm.idx-1,'+$m+')+1)'
            $name='"'+$units[0].name.Replace('001','"&amp;RIGHT("000"&amp;'+$choose+',3)&amp;"')+'"'
        }
        $left=$p+'!$A$1'
        $right=$q+'!$A$1'
        $read=switch($method){
            'direct'   {if($a -eq $b){$left}else{"IF($x=1,$left,$right)"}}
            'indirect' {'INDIRECT('+$name+'&amp;"!A1")'}
            'ref'      {if($a -eq $b){"_xlfn.SHEET($left)-1"}else{"IF($x=1,_xlfn.SHEET($left),_xlfn.SHEET($right))-1"}}
            'text'     {"_xlfn.SHEET($name)-1"}
            'length'   {"LEN($name)-$($p.Length)+$choose"}
        }
        if($where -eq 'live'){return "$read-$($m-1)"}
        "$read-$choose+$x"
    }
    $body=Get-TabExpression 1
    # The expression above still names the same sheet and expects value M.
    if($move){
        $units[$position-1],$units[$m-1]=$units[$m-1],$units[$position-1]
    }
    if($spill){
        $seq="_xlfn.SEQUENCE($n)"
        $formula=if($map){"_xlfn.MAP($seq,_xlfn.LAMBDA(_xlpm.idx,_xlpm.idx+$body))"}else{"$seq+$body"}
        Write-FanBook $Job {
            param($xml)
            $null=$xml.Append('<row r="1"><c r="A1"><v>1</v></c><c r="B1" cm="1"><f t="array" ref="B1">'+$formula+'</f></c></row>')
        } '' $units[0..($m-1)] $Template
        return
    }
    Write-FanBook $Job {
        param($xml)
        for($r=1;$r -le $n;$r++){
            $expr=if($shared){'$C$1'}elseif($where -eq 'cycle'){Get-TabExpression $r}else{$body}
            $null=$xml.Append('<row r="'+$r+'">')
            if($r -eq 1){$null=$xml.Append('<c r="A1"><v>1</v></c>')}
            $null=$xml.Append('<c r="B'+$r+'"><f>'+$expr+'+ROW()</f></c>')
            if($shared -and $r -eq 1){$null=$xml.Append('<c r="C1"><f>'+$body+'</f></c>')}
            $null=$xml.Append('</row>')
        }
    } '' $units[0..($m-1)]
}
