# Each search returns twice the one-based position, either as a value
# from the table or as two times a matching index. Between adjacent
# values the next smaller key is always the expected one.
$GatherMethods='match','lookup','vertical','binary','return','forward','reverse','smaller','last','exact','index',
               'larger','switch','floor','prefer','find','mode','gap','gapbinary','toggle'
$GatherShapes=foreach($method in $GatherMethods){
    foreach($source in 'range','ref','array','generated'){
        foreach($suffix in '','-vector','-edge','-edge-vector'){"$method-$source$suffix"}
    }
}

function New-GatherBook($Job,$Template){
    $n=[int]$Job.rows
    $m=[int]$Job.cols
    $method,$source=$Job.shape.Split('-')[0,1]
    $vector=$Job.shape.EndsWith('-vector')
    $seq="_xlfn.SEQUENCE($n)"
    $idx=if($vector){$seq}else{'_xlpm.idx'}
    $period=if($Job.shape.Contains('-edge')){2}else{$m-1}
    $pos="MOD($idx-1,$period)"+'+$A$1'
    if($method -in 'mode','gap','gapbinary','toggle'){$pos="MOD($idx-1,$period)+1"}
    if($method -in 'reverse','last'){$pos="$($m+1)-($pos)"}
    $key="2*($pos)"
    $range="C1:C$m"
    $table=if($source -eq 'range'){$range}else{'_xlpm.src'}
    $read=switch($method){
        'match'    {"2*MATCH($key,$table,1)"}
        'lookup'   {"LOOKUP($key,$table)"}
        'vertical' {"VLOOKUP($key,$table,1,TRUE)"}
        'binary'   {"2*_xlfn.XMATCH($key,$table,0,2)"}
        'return'   {"_xlfn.XLOOKUP($key,$table,$table,0,0,2)"}
        'forward'  {"2*_xlfn.XMATCH($key,$table,0,1)"}
        'reverse'  {"2*_xlfn.XMATCH($key,$table,0,-1)"}
        'smaller'  {"2*_xlfn.XMATCH($key,$table,-1,1)"}
        'larger'   {"2*_xlfn.XMATCH($key,$table,1,1)"}
        {$_ -in 'switch','mode'} {"2*_xlfn.XMATCH($key,$table,1-"+'$A$1'+",1)"}
        'gap'       {"2*_xlfn.XMATCH($key+1,$table,-1,1)"}
        'gapbinary' {"2*_xlfn.XMATCH($key+1,$table,-1,2)"}
        'toggle'    {"2*_xlfn.XMATCH($key+"+'$A$1'+"-1,$table,-1,1)"}
        'floor'    {"2*_xlfn.XMATCH($key,$table,-1,2)"}
        'prefer'   {"_xlfn.XLOOKUP($key,$table,$table,0,-1,1)"}
        'find'     {"_xlfn.XLOOKUP($key,$table,$table,0,0,1)"}
        'last'     {"2*_xlfn.XMATCH($key,$table,-1,-1)"}
        'exact'    {"2*MATCH($key,$table,0)"}
        'index'    {"INDEX($table,$pos)"}
    }
    $body="$idx+$read-$key"
    $expr=if($vector){$body}else{"_xlfn.MAP($seq,_xlfn.LAMBDA($idx,$body))"}
    if($source -ne 'range'){
        $inputArray=switch($source){
            'ref'       {$range}
            'array'     {"$range+0"}
            'generated' {"2*_xlfn.SEQUENCE($m)"}
        }
        $expr="_xlfn.LET(_xlpm.src,$inputArray,$expr)"
    }
    Write-SpillBook $Job $Template $expr {
        param($writer,$anchor)
        for($r=1;$r -le $m;$r++){
            $writer.Write('<row r="'+$r+'">')
            if($r -eq 1){$writer.Write($anchor)}
            $writer.Write('<c r="C'+$r+'"><v>'+(2*$r)+'</v></c></row>')
        }
    }
}
