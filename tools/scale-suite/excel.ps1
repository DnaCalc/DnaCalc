# Called only by the repository's private session host.
param([Parameter(Mandatory)][string]$Folder,[Parameter(Mandatory)]$OwnedExcel)
$ErrorActionPreference='Stop'
$xl=$OwnedExcel
if(!$env:DNACALC_EXCEL_SESSION -or $xl.Workbooks.Count){throw 'Expected a fresh, empty private session'}
Add-Type -TypeDefinition @'
public static class ScaleCheck {
    public static void Verify(object[,] values,int rows,int cols,int start,bool vertical) {
        if (values.GetLength(1)!=cols || values.GetLength(0)<rows) throw new System.Exception("Incorrect result dimensions");
        for (int i=0;i<values.GetLength(0);i++) for (int j=0;j<cols;j++) {
            object x=values[i+values.GetLowerBound(0),j+values.GetLowerBound(1)];
            int n=start+(vertical?j*rows+i:i*cols+j);
            if (i>=rows ? x!=null : !(x is double) || (double)x!=n)
                throw new System.Exception("Incorrect output at zero-based offset "+i+","+j+" got "+x);
        }
    }
}
'@
function Measure-Edge($Cell,$Direction,$Want){
    $target=$Cell.End($Direction)
    if($target.Row -ne $Want){throw "Expected edge at row $Want, got $($target.Row)"}
    $watch=[Diagnostics.Stopwatch]::StartNew()
    for($i=0;$i -lt 24;$i++){$target=$Cell.End($Direction)}
    $us=$watch.Elapsed.TotalMicroseconds/24
    if($target.Row -ne $Want){throw 'Changed destination'}
    return $us
}
function Measure-Four($Range,$First,$Stride){
    $values=$Range.Value2
    $watch=[Diagnostics.Stopwatch]::StartNew()
    for($i=0;$i -lt 16;$i++){$values=$Range.Value2}
    $us=$watch.Elapsed.TotalMicroseconds/16
    for($i=0;$i -lt 4;$i++){
        if($values[($i+1),1] -ne $First+$Stride*$i){throw 'Changed projection'}
    }
    return $us
}
foreach($job in (Get-Content "$Folder/jobs.json" -Raw|ConvertFrom-Json)){
    $book=$null
    $phase='open'
    try{
        $path=[IO.Path]::GetFullPath($job.path)
        if((Split-Path $path) -ne $Folder -or $path -notlike '*.xlsx' -or (Get-FileHash -LiteralPath $path).Hash -ne $job.hash){throw 'Unexpected generated workbook'}
        $n=[int]$job.rows
        $c=[int]$job.cols
        $isResize=$job.shape -eq 'resize'
        $vertical=$job.shape -in 'index','hash','direct'
        $initial=if($isResize){$n}else{1}
        $local=1
        $value=$initial
        $watch=[Diagnostics.Stopwatch]::StartNew()
        $book=$xl.Workbooks.Open($path,0,$true)
        $open=$watch.Elapsed.TotalMicroseconds
        if($job.extract){
            $want=if($job.shape -match '-v2(-|$)'){2}else{1}
            if($book.CompatibilityVersion -ne $want){throw "Expected workbook compatibility version $want"}
        }
        $xl.Calculation=-4105
        $sheet=$book.Worksheets.Item(1)
        $a1=$sheet.Range('A1')
        if($job.outputs -or $job.aggregate -or $job.unique -or $job.slice -or $job.lookup){
            $count=if($job.outputs){[int]$job.outputs}else{$n}
            $block=$sheet.Range("B1:B$count")
            $phases=[ordered]@{}
            $steps='warmup','full','edit'
            if($job.levelGrid -or $job.choices -or $job.lineScan -or $job.occupancy -or $job.fit -or $job.arrayReach -or $job.implicit -or $job.extract -or $job.records -or $job.trials -or $job.textScan -or $job.calendar -or $job.sheetRefs -or $job.areas -or $job.branches -or $job.window -or $job.wave -or $job.rank -or $job.interleave -or $job.span -or $job.roles -or $job.criteria -or $job.histogram -or $job.orderStats -or $job.captures -or $job.footprint -or $job.carry -or $job.gather -or $job.grouping -or $job.names){$steps+='restore','reedit'}
            foreach($phase in $steps){
                $write=$phase -in 'edit','restore','reedit'
                $v=if($phase -in 'edit','reedit'){2}else{1}
                $watch.Restart()
                if($write){$a1.Value2=[double]$v}else{$xl.CalculateFull()}
                $phases[$phase]=$watch.Elapsed.TotalMicroseconds
                if($xl.CalculationState -ne 0){throw 'Calculation still pending'}
                $first=$v+1
                [ScaleCheck]::Verify($block.Value2,$count,1,$first,$false)
                if(($job.levelGrid -or $job.choices -or $job.lineScan -or $job.occupancy -or $job.fit -or $job.arrayReach -or $job.implicit -or $job.extract -or $job.records -or $job.trials -or $job.textScan -or $job.calendar -or $job.sheetRefs -or $job.areas -or $job.branches -or $job.roles -or $job.nameSpill -or $job.histogram -or $job.orderStats -or $job.captures -or $job.footprint -or $job.carry -or $job.gather -or $job.grouping -or $job.unique -or $job.slice -or $job.rank) -and $null -ne $sheet.Range("B$($count+1)").Value2){throw 'Unexpected extra result'}
            }
            [ordered]@{shape=$job.shape;rows=$n;cols=$c;sample=$job.sample
                version=$xl.Version;build=$xl.Build;threads=$xl.MultiThreadedCalculation.ThreadCount
                open=$open;phases=$phases}|ConvertTo-Json -Depth 5 -Compress|Add-Content "$Folder/excel.jsonl"
            continue
        }
        $a2=$sheet.Range('A2')
        $top=$sheet.Range('B3')
        $bottom=$sheet.Range("B$($n+2)")
        $block=$top.Resize($n,$c)
        $phases=[ordered]@{}
        foreach($phase in 'warmup','full','local','edit','restore'){
            $watch.Restart()
            switch($phase){
                'warmup' {$xl.CalculateFull()}
                'full' {$xl.CalculateFull()}
                'local' {$local=2;$a2.Value2=[double]$local}
                'edit' {$value=if($isResize){[math]::Floor($n/2)}else{2};$a1.Value2=[double]$value}
                'restore' {$value=$initial;$a1.Value2=[double]$value}
            }
            $phases[$phase]=$watch.Elapsed.TotalMicroseconds
            if($xl.CalculationState -ne 0){throw 'Calculation still pending'}
            $rowsNow=if($isResize){$value}else{$n}
            $start=if($isResize){1}else{$value}
            [ScaleCheck]::Verify($block.Value2,$rowsNow,$c,$start,$vertical)
            if($sheet.Range('B1').Value2 -ne 2*$local){throw 'Incorrect local dependent'}
            if($top.End(-4121).Row -ne $rowsNow+2){throw 'Unexpected spill bottom'}
        }
        $phase='navigation'
        $stride=if($vertical){1}else{$c}
        $result=[ordered]@{shape=$job.shape;rows=$n;cols=$c;sample=$job.sample
            version=$xl.Version;build=$xl.Build;threads=$xl.MultiThreadedCalculation.ThreadCount
            head4=(Measure-Four ($sheet.Range('B3:B6')) 1 $stride)
            tail4=(Measure-Four ($sheet.Range("B$($n-1):B$($n+2)")) (1+($n-4)*$stride) $stride)
            open=$open;phases=$phases;near=(Measure-Edge $a1 -4121 2)
            down=(Measure-Edge $top -4121 ($n+2));up=(Measure-Edge $bottom -4162 3)}
        $result|ConvertTo-Json -Depth 5 -Compress|Add-Content "$Folder/excel.jsonl"
    } catch {
        [ordered]@{case=$job.path;phase=$phase;reason=$_.Exception.ToString()}|ConvertTo-Json -Compress|Add-Content "$Folder/excel-errors.jsonl"
    } finally {
        if($null -ne $book){$book.Close($false)}
    }
}
