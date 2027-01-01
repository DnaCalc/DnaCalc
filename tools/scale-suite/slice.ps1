# One populated line inside a sparse rectangle. Vary kept length and the
# number of lines in the source separately. Each shape returns 1..N plus A1.
$SliceVariants=foreach($method in 'direct','index','choose','take','drop','filter','lookup','compact','scan','rowpack','narrow','choose-id'){
    foreach($suffix in '','-last','-row','-row-last'){"$method$suffix"}
}

function Get-SliceColumn([int]$Index){
    $name=''
    while($Index -gt 0){
        $Index--
        $name=[char](65+($Index%26))+$name
        $Index=[math]::Floor($Index/26)
    }
    return $name
}

function New-SliceBook($Job,$Template){
    $n=[int]$Job.rows
    $width=[int]$Job.cols
    $horizontal=$Job.shape.Contains('-row')
    $last=$Job.shape.EndsWith('-last')
    $which=if($last){$width}else{1}
    $signed=if($last){-1}else{1}
    $discard=if($last){$width-1}else{1-$width}
    $endCol=if($horizontal){Get-SliceColumn ($n+2)}else{Get-SliceColumn ($width+2)}
    $endRow=if($horizontal){$width}else{$n}
    $area='C1:'+$endCol+$endRow
    if($horizontal){
        $maskCol=Get-SliceColumn ($n+3)
        $mask=$maskCol+'1:'+$maskCol+$width
        $kept='C'+$which+':'+$endCol+$which
        $selector='_xlfn.CHOOSEROWS'
        $take="_xlfn.TAKE($area,$signed)"
        $drop="_xlfn.DROP($area,$discard)"
        $index="INDEX($area,$which,0)"
    }else{
        $keptCol=Get-SliceColumn ($which+2)
        $mask='C'+($n+1)+':'+$endCol+($n+1)
        $kept=$keptCol+'1:'+$keptCol+$n
        $selector='_xlfn.CHOOSECOLS'
        $take="_xlfn.TAKE($area,,$signed)"
        $drop="_xlfn.DROP($area,,$discard)"
        $index="INDEX($area,0,$which)"
    }
    $method=$Job.shape.Replace('-row','').Replace('-last','')
    $expression=switch ($method){
        'direct'    {$kept}
        'index'     {$index}
        'choose'    {"$selector($area,$signed)"}
        'choose-id' {"$selector($kept,1)"}
        'narrow'    {"$selector($take,1)"}
        'take'      {$take}
        'drop'      {$drop}
        'filter'    {"_xlfn._xlws.FILTER($area,$mask=1)"}
        'lookup'    {"_xlfn.XLOOKUP(1,$mask,$area)"}
        'compact'   {"_xlfn.TOCOL($area,1)"}
        'scan'      {"_xlfn.TOCOL($area,1,1)"}
        'rowpack'   {"TRANSPOSE(_xlfn.TOROW($area,1))"}
        default     {throw "Unknown method $method"}
    }
    if($horizontal -and $method -notin 'compact','scan','rowpack'){$expression="TRANSPOSE($expression)"}

    Write-SpillBook $Job $Template $expression {
        param($writer,$anchor)
        # Only the selected line has numbers. The mask and the -1 marker are
        # outside the source. The marker keeps the far corner in the used area.
        if($horizontal){
            $writer.Write('<row r="1">'+$anchor)
            if($last){$writer.Write('</row><row r="'+$which+'">')}
            for($i=1;$i -le $n;$i++){
                $letter=Get-SliceColumn ($i+2)
                $writer.Write('<c r="'+$letter+$which+'"><v>'+$i+'</v></c>')
            }
            $writer.Write('<c r="'+$maskCol+$which+'"><v>1</v></c></row>')
            $writer.Write('<row r="'+($width+1)+'"><c r="'+$maskCol+($width+1)+'"><v>-1</v></c></row>')
        }else{
            for($i=1;$i -le $n;$i++){
                $writer.Write('<row r="'+$i+'">')
                if($i -eq 1){$writer.Write($anchor)}
                $writer.Write('<c r="'+$keptCol+$i+'"><v>'+$i+'</v></c></row>')
            }
            $writer.Write('<row r="'+($n+1)+'"><c r="'+$keptCol+($n+1)+'"><v>1</v></c></row>')
            $writer.Write('<row r="'+($n+2)+'"><c r="'+$endCol+($n+2)+'"><v>-1</v></c></row>')
        }
    }
}
