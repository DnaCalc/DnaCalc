# Summarize completed runs. A slope is a local observation, not an asymptotic claim.
param([Parameter(Mandatory)][string]$Folder)
$ErrorActionPreference='Stop'
function Get-Median([double[]]$Values){
    [array]$sorted=$Values|Sort-Object
    ($sorted[[int][math]::Floor(($sorted.Count-1)/2)] + $sorted[[int][math]::Floor($sorted.Count/2)])/2
}
$points=foreach($engine in 'dna','excel'){
    if(!(Test-Path "$Folder/$engine.jsonl")){continue}
    if($engine -eq 'excel'){
        $g=Get-Content "$Folder/guard.json" -Raw|ConvertFrom-Json
        if($g.exit -or $g.findings -or $g.foreground_hits -or $g.visible_on_user_desktop -or !$g.owned_pids){throw 'Invalid Excel guard'}
    }
    Get-Content "$Folder/$engine.jsonl"|ForEach-Object {
        $sample=$_|ConvertFrom-Json
        $phases=@($sample.phases.psobject.Properties.Name|Where-Object {$_ -and $_ -ne 'warmup' -and $_ -notlike '*_published'})
        foreach($phase in ($phases + @('open','near','down','up','used_end','head4','tail4','before_first_peak_private_bytes','after_first_peak_private_bytes','peak_private_bytes','peak_ws_bytes'))){
            $v=if($phase -in $phases){$sample.phases.$phase}else{$sample.$phase}
            if($null -eq $v){continue}
            $unit=if($phase.EndsWith('_bytes')){'bytes'}else{'us'}
            [pscustomobject]@{engine=$engine;shape=$sample.shape;rows=$sample.rows;cols=$sample.cols
                threads=$sample.threads;sample=$sample.sample;phase=$phase;unit=$unit;value=[double]$v}
        }
    }
}
$medians=@(foreach($group in ($points|Group-Object engine,shape,rows,cols,threads,phase)){
    $p=$group.Group[0]
    $values=$group.Group.value
    $bounds=$values|Measure-Object -Minimum -Maximum
    [pscustomobject]@{engine=$p.engine;shape=$p.shape;rows=$p.rows;cols=$p.cols;threads=$p.threads
        phase=$p.phase;unit=$p.unit;runs=$group.Count;median=(Get-Median $values)
        min=$bounds.Minimum;max=$bounds.Maximum}
})
$medians|Export-Csv -LiteralPath "$Folder/medians.csv"
$steps=foreach($axis in 'rows','cols'){
    $fixed=if($axis -eq 'rows'){'cols'}else{'rows'}
    foreach($series in ($medians|Group-Object engine,shape,threads,phase,$fixed)){
        $last=$null
        foreach($p in ($series.Group|Sort-Object -Property $axis)){
            if($last -and $last.median -gt 0 -and $p.median -gt 0){
                $ratio=$p.median/$last.median
                [pscustomobject]@{engine=$p.engine;shape=$p.shape;axis=$axis;fixed_size=$p.$fixed
                    threads=$p.threads;phase=$p.phase;unit=$p.unit;from=$last.$axis;to=$p.$axis
                    low=$last.median;high=$p.median;ratio=$ratio
                    # No multiplicative change in size is defined from zero extra rows.
                    exponent=if($last.$axis -gt 0){[math]::Log($ratio)/[math]::Log($p.$axis/$last.$axis)}
                    min_runs=[math]::Min($last.runs,$p.runs)}
            }
            $last=$p
        }
    }
}
if($steps){$steps|Export-Csv -LiteralPath "$Folder/growth.csv"}
Write-Output "Scale results in $Folder"
