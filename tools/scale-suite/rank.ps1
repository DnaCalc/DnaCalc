. "$PSScriptRoot/screen.ps1"
# D groups IDs in C. E breaks ties. The final order
# is ascending, so the fan oracle can check every spilled row after edits.
$RankShapes=foreach($kind in 'by','array','single','sort','third','both','switch','switch-array',
        'indirect','offset','indirect-array','indirect-single','offset-single'){
    foreach($order in '','-asc','-zip'){
        foreach($span in '','-one'){"$kind$order$span","$kind$order$span-calc"}
    }
}

# Vary the number of formula precedents separately from the length
# of the output. The rest of E contains literals.
$ReadShapes='read','plus','direct-plus','sort-plus','material','filter','filter-plus',
    'sum-plus','sort-key','second','second-ref','second-offset','second-direct',
    'second-static','second-last','third-key','pre-first','pre-last','pre-rows','pre-dead','pre-other','pre-at',
    'distinct','distinct-plus','distinct-direct',
    'distinct-static','swap','fixed','swap-offset','fixed-offset'
$RankShapes+=$ReadShapes

function New-ReadBook($Job,$Template){
    $n=[int]$Job.rows
    $k=[int]$Job.cols
    $ref='INDIRECT("E1:E'+$n+'")'
    $offset="OFFSET(E1,0,0,$n,1)"
    $dual=$Job.shape -match '^(swap|fixed)'
    $change=$Job.shape.StartsWith('swap')
    $prefix="_xlfn.SORTBY(C1:C$n,D1:D$n,1,"
    $expr=switch($Job.shape){
        'read'          {$ref}
        'plus'          {"($ref+0)"}
        'direct-plus'   {"(E1:E$n+0)"}
        'sort-plus'     {"_xlfn._xlws.SORT($ref+0)"}
        'material'      {"_xlfn._xlws.SORT($ref)"}
        'filter'        {"_xlfn._xlws.FILTER($ref,C1:C$n&gt;0)"}
        'filter-plus'   {"_xlfn._xlws.FILTER($ref+0,C1:C$n&gt;0)"}
        'sum-plus'      {"C1:C$n+SUM($ref+0)-"+($n*($n+1)/2)}
        'sort-key'      {"_xlfn.SORTBY(C1:C$n,$ref+0,1)"}
        'distinct'      {"_xlfn.UNIQUE($ref)"}
        'distinct-plus' {"_xlfn.UNIQUE($ref+0)"}
        'distinct-direct' {"_xlfn.UNIQUE(E1:E$n+0)"}
        'distinct-static' {"_xlfn.UNIQUE($ref+0)+0*SUM(E1:E$n)"}
        'second-last'   {"$prefix$ref+0,1)"}
        'second'        {"$prefix$ref+0,1)"}
        'second-ref'    {"$prefix$ref,1)"}
        'second-offset' {"$prefix$offset+0,1)"}
        'second-direct' {"${prefix}E1:E$n+0,1)"}
        'second-static' {"$prefix$ref+0,1)+0*SUM(E1:E$n)"}
        'pre-first'     {"$prefix$ref+0,1)+0*E1"}
        'pre-at'        {"$prefix$ref+0,1)+0*E$k"}
        'pre-last'      {"$prefix$ref+0,1)+0*E$n"}
        'pre-rows'      {"$prefix$ref+0,1)+0*ROWS(E1:E$n)"}
        'pre-dead'      {"$prefix$ref+0,1)+IF(FALSE,SUM(E1:E$n),0)"}
        'pre-other'     {"$prefix$ref+0,1)+0*SUM(C1:C$n)"}
        'third-key'     {"${prefix}D1:D$n,1,$ref+0,1)"}
        'swap'          {$prefix+'INDIRECT(IF($A$1=1,"E1:E'+$n+'","F1:F'+$n+'"))+0,1)'}
        'fixed'         {$prefix+'INDIRECT(IF($A$1=1,"E1:E'+$n+'","E1:E'+$n+'"))+0,1)'}
        'swap-offset'   {$prefix+'OFFSET(E1,0,$A$1-1,'+$n+',1)+0,1)'}
        'fixed-offset'  {$prefix+'OFFSET(E1,0,0*($A$1-1),'+$n+',1)+0,1)'}
        default         {throw "Unknown read method $($Job.shape)"}
    }
    Write-SpillBook $Job $Template $expr {
        param($writer,$anchor)
        for($i=1;$i -le $n;$i++){
            $writer.Write('<row r="'+$i+'">')
            if($i -eq 1){$writer.Write($anchor)}
            $literal='<v>'+$i+'</v>'
            $formulaRow=if($Job.shape -eq 'pre-at'){$true}elseif($Job.shape -eq 'second-last'){$i -gt $n-$k}else{$i -le $k}
            $cell=if(!$formulaRow){$literal}
                elseif($change){'<f>C'+$i+'*(3-2*$A$1)</f>'}
                else{'<f>C'+$i+'+0*$A$1</f>'}
            $writer.Write('<c r="C'+$i+'">'+$literal+'</c><c r="D'+$i+'"><v>1</v></c><c r="E'+$i+'">'+$cell+'</c>')
            if($dual){
                # In swap cases the inactive column negates the first K IDs.
                # Selecting it changes the ascending order when K >= 2.
                $other=if($i -le $k){'<f>C'+$i+'*(2*$A$1-3)</f>'}else{$literal}
                $writer.Write('<c r="F'+$i+'">'+$other+'</c>')
            }
            $writer.Write('</row>')
        }
    }
}

function New-RankBook($Job,$Template){
    if($Job.shape -clike 'screen-*'){New-ScreenBook $Job $Template;return}
    if($Job.shape -cin $ReadShapes){New-ReadBook $Job $Template;return}
    $n=[int]$Job.rows
    $group=[int]$Job.cols
    $one=$Job.shape.Contains('-one')
    $calc=$Job.shape.EndsWith('-calc')
    $asc=$Job.shape.Contains('-asc')
    $alternating=$Job.shape.Contains('-zip')
    $kind=$Job.shape.Replace('-calc','').Replace('-one','').Replace('-asc','').Replace('-zip','')
    $values="C1:C$n"
    $key="D1:D$n"
    $tie="E1:E$n"
    $primary='IF($A$1=1,'+$key+','+$values+')'
    $ref='INDIRECT("'+$tie+'")'
    $offset="OFFSET(E1,0,0,$n,1)"
    $expr=switch($kind){
        'by'           {"_xlfn.SORTBY($values,$key,1,$tie,1)"}
        'array'        {"_xlfn.SORTBY($values,$key,1,$tie+0,1)"}
        'single'       {"_xlfn.SORTBY($values,$tie,1)"}
        'sort'         {"_xlfn._xlws.SORT($values)"}
        'third'        {"_xlfn.SORTBY($values,$key,1,$key,1,$tie,1)"}
        'both'         {"_xlfn.SORTBY($values,$key,1,$key+0,1,$tie+0,1)"}
        'switch'       {"_xlfn.SORTBY($values,$primary,1,$tie,1)"}
        'switch-array' {"_xlfn.SORTBY($values,$primary,1,$tie+0,1)"}
        'indirect'     {"_xlfn.SORTBY($values,$key,1,$ref,1)"}
        'offset'       {"_xlfn.SORTBY($values,$key,1,$offset,1)"}
        'indirect-array' {"_xlfn.SORTBY($values,$key,1,$ref+0,1)"}
        'indirect-single' {"_xlfn.SORTBY($values,$ref,1)"}
        'offset-single' {"_xlfn.SORTBY($values,$offset,1)"}
        default        {throw "Unknown ranking method $kind"}
    }
    # Reversing both the key and the sort direction preserves ascending
    # results. A stale calculated key puts tied rows in the wrong order.
    if($calc -and $kind -ne 'sort'){$expr=$expr.Substring(0,$expr.Length-2)+'3-2*$A$1)'}
    Write-SpillBook $Job $Template $expr {
        param($writer,$anchor)
        for($i=1;$i -le $n;$i++){
            $id=if($asc){$i}elseif($alternating){
                if($i%2){($i+1)/2}else{$n+1-$i/2}
            }else{$n+1-$i}
            $bucket=if($one -and $id -gt $group){$id}else{1+[Math]::Floor(($id-1)/$group)}
            $cell=if($calc){'<f>C'+$i+'*(3-2*$A$1)</f>'}else{'<v>'+$id+'</v>'}
            $writer.Write('<row r="'+$i+'">')
            if($i -eq 1){$writer.Write($anchor)}
            $writer.Write('<c r="C'+$i+'"><v>'+$id+'</v></c><c r="D'+$i+'"><v>'+$bucket+'</v></c><c r="E'+$i+'">'+$cell+'</c></row>')
        }
    }
}
