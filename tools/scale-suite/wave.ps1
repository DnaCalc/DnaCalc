# Each chain consists of dynamic arrays in C. B checks both C and D,
# including removal of old spill cells, without consulting the input A1.
$WaveShapes=foreach($kind in 'independent','anchor','tail','hash','fixed-anchor','fixed-tail',
        'blocked-independent','blocked-anchor','blocked-tail'){
    foreach($suffix in '','-up','-flip','-up-flip'){"$kind$suffix"}
}
$ScalarShapes=@('scalar','error','denied3','denied4','denied64','denied256',
    'one','quarter','half','last','even')
foreach($kind in $ScalarShapes){$WaveShapes+=$kind,"$kind-flip"}
foreach($kind in 'error','one','quarter','half','last','even'){
    $WaveShapes+="plain-$kind","marked-$kind"
}

function New-WaveBook($Job,$Template){
    $depth=[int]$Job.rows
    $up=$Job.shape.Contains('-up')
    $flip=$Job.shape.EndsWith('-flip')
    $blockedState=$Job.shape.StartsWith('blocked-')
    $fixed=$Job.shape.StartsWith('fixed-')
    $plain=$Job.shape.StartsWith('plain-')
    $padding=$plain -or $Job.shape.StartsWith('marked-')
    $link=($Job.shape.Replace('-up','').Replace('-flip','').Split('-'))[-1]
    $wide='_xlfn.SEQUENCE(1,2,2,0)'
    # The literal in E blocks any request for three or more columns.
    $narrow=if($blockedState){'_xlfn.SEQUENCE(1,3,1,0)'}
        elseif($fixed){'_xlfn.SEQUENCE(1,2,1,0)'}
        else{'_xlfn.SEQUENCE(1,1,1,0)'}
    # These controls never successfully fill D, even during recovery.
    $single=$link -cin $ScalarShapes
    $errorType=if($blockedState){9}else{0}
    if($single){
        $wide='_xlfn.SEQUENCE(1,1,2,0)'
        if($link.StartsWith('denied')){
            $narrow='_xlfn.SEQUENCE(1,'+$link.Substring(6)+',1,0)'
            $errorType=9
        }elseif($link -ne 'scalar'){
            $narrow='NA()'
            $errorType=7
        }
    }
    $signal=if($flip){'$A$1=1'}else{'$A$1=2'}

    Write-SpillBook $Job $Template $null {
        param($writer,$inputCell)
        for($i=1;$i -le $Job.outputs;$i++){
            $root=if($up){$i%$depth -eq 0}else{($i-1)%$depth -eq 0}
            $prev=if($up){$i+1}else{$i-1}
            $test=if($root -or $link -eq 'independent' -or $single){$signal}
                elseif($link -eq 'anchor'){"C$prev=2"}
                elseif($link -eq 'tail'){"D$prev=2"}
                else{"COLUMNS(_xlfn.ANCHORARRAY(C$prev))=2"}
            # A mixed sheet has the same number of errors in every variant.
            # Vary which formulas request a blocked spill instead of NA().
            $deny=switch($link){
                'one'     {$i -eq 1}
                'quarter' {$i -le $Job.outputs/4}
                'half'    {$i -le $Job.outputs/2}
                'last'    {$i -gt $Job.outputs/2}
                'even'    {$i%2 -eq 0}
                default   {$false}
            }
            $request=if($deny){'_xlfn.SEQUENCE(1,3,1,0)'}else{$narrow}
            $errorCode=if($deny){9}else{$errorType}
            $formula="IF(IFERROR($test,0),$wide,$request)"
            # Identical scalar filler formulas. Only their array metadata varies.
            $array=$true
            if($padding -and !$deny){
                $formula="IF(IFERROR($test,0),2,NA())"
                $array=!$plain
            }

            $off=if($errorCode){"AND(IFERROR(ERROR.TYPE(C$i),0)=$errorCode,ISBLANK(D$i))"}
                elseif($fixed){"AND(C$i=1,D$i=1)"}
                else{"AND(C$i=1,ISBLANK(D$i))"}
            $on=if($single){"IFERROR(AND(C$i=2,ISBLANK(D$i)),0)"}else{"IFERROR(AND(C$i=2,D$i=2),0)"}
            $code=if($flip){"IF($on,1,IF($off,2,0))"}else{"IF($on,2,IF($off,1,0))"}
            $writer.Write('<row r="'+$i+'">')
            if($i -eq 1){$writer.Write($inputCell)}
            $writer.Write('<c r="B'+$i+'"><f>ROW()+'+$code+'</f></c>')
            if($array){
                $writer.Write('<c r="C'+$i+'" cm="1"><f t="array" ref="C'+$i+'">'+$formula+'</f></c>')
            }else{
                $writer.Write('<c r="C'+$i+'"><f>'+$formula+'</f></c>')
            }
            $writer.Write('<c r="E'+$i+'"><v>99</v></c></row>')
        }
    }
}
