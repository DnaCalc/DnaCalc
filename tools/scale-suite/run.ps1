# Run from the repository root with pwsh. Only generated workbooks enter the Excel job.
[CmdletBinding()]
param(
    [string]$Shapes='grid,spill,strips,resize,direct,index,hash',
    [Alias('Readers','Distinct','Length','Depth','Active','Bins')][string]$Rows='256,1024,4096',
    [Alias('Inputs','Tabs','Copies','Width','Chains','Group','Passive','Extra','Levels')][string]$Columns='4',
    [ValidateRange(1,64)][int]$Threads=1,
    [ValidateRange(1,30)][int]$Runs=3,
    [ValidateRange(1,600)][int]$Seconds=45,
    [ValidateRange(128,8192)][int]$PrivateMiB=1536,
    [string]$Out="target/scale-$([guid]::NewGuid().ToString('N'))",
    [string]$Runner='target/perf/xtask-harness.exe',
    [switch]$Excel,
    [switch]$Aggregate,
    [switch]$Lookup,
    [switch]$LevelGrid,
    [switch]$Choices,
    [switch]$LineScan,
    [switch]$Occupancy,
    [switch]$Fit,
    [switch]$ArrayReach,
    [switch]$Implicit,
    [switch]$Extract,
    [switch]$Records,
    [switch]$Trials,
    [switch]$TextScan,
    [switch]$Calendar,
    [switch]$SheetRefs,
    [switch]$Areas,
    [switch]$Branches,
    [switch]$Window,
    [switch]$Wave,
    [switch]$Rank,
    [switch]$Interleave,
    [switch]$Criteria,
    [switch]$Roles,
    [switch]$Histogram,
    [switch]$OrderStats,
    [switch]$Captures,
    [switch]$Footprint,
    [switch]$Carry,
    [switch]$Gather,
    [switch]$Names,
    [switch]$Grouping,
    [Alias('Span')][switch]$WholeAxis,
    [switch]$Unique,
    [switch]$Slice
)
$ErrorActionPreference='Stop'
if (!$IsWindows -or !(Test-Path tools/excel-session/submit.ps1)) {throw 'Use Windows pwsh at the repository root.'}
$exe=(Resolve-Path -LiteralPath $Runner).Path
$Out=[IO.Path]::GetFullPath($Out)
if(Test-Path -LiteralPath $Out){throw 'Choose a new output folder.'}
$families=@($Aggregate,$Unique,$Slice,$Lookup,$LevelGrid,$Occupancy,$LineScan,$Choices,$Fit,$ArrayReach,$Implicit,$Extract,$Records,$Trials,$TextScan,$Calendar,$SheetRefs,$Areas,$Branches,$Window,$Wave,$Rank,$Interleave,$Roles,$Histogram,$OrderStats,$Captures,$Footprint,$Carry,$Gather,$Names,$Grouping,$Criteria,$WholeAxis|Where-Object {$_})
if($families.Count -gt 1){throw 'Choose one benchmark family.'}
if($families.Count){
    . "$PSScriptRoot/aggregate.ps1"
}
if($Roles -or $Histogram -or $OrderStats -or $Captures -or $Footprint -or $Carry -or $Gather -or $Names -or $Grouping -or $Unique -or $Slice -or $Wave -or $Rank -or $Interleave){. "$PSScriptRoot/spill-book.ps1"}
if($Roles){
    . "$PSScriptRoot/roles.ps1"
    if(!$PSBoundParameters.ContainsKey('Shapes')){$Shapes='sum-plain,sum-marked,sum-legacy,point-plain,point-marked'}
    if(!$PSBoundParameters.ContainsKey('Rows')){$Rows='16,64,256'}
    if(!$PSBoundParameters.ContainsKey('Columns')){$Columns='128,1024,8192'}
}elseif($Histogram){
    . "$PSScriptRoot/histogram.ps1"
    if(!$PSBoundParameters.ContainsKey('Shapes')){$Shapes='cycle,cycle-down,above,boundary,generated'}
    if(!$PSBoundParameters.ContainsKey('Rows')){$Rows='64,256,1024'}
    if(!$PSBoundParameters.ContainsKey('Columns')){$Columns='256,1024,4096'}
}elseif($OrderStats){
    . "$PSScriptRoot/order.ps1"
    if(!$PSBoundParameters.ContainsKey('Shapes')){$Shapes='small-shuffled-vector,large-shuffled-vector,sort-shuffled-vector,index-shuffled-vector'}
    if(!$PSBoundParameters.ContainsKey('Rows')){$Rows='8,32,128'}
    if(!$PSBoundParameters.ContainsKey('Columns')){$Columns='257,1025,4097'}
}elseif($Captures){
    . "$PSScriptRoot/captures.ps1"
    if(!$PSBoundParameters.ContainsKey('Shapes')){$Shapes='map-first,map-last,identity-first,identity-last'}
    if(!$PSBoundParameters.ContainsKey('Rows')){$Rows='128,2048'}
    if(!$PSBoundParameters.ContainsKey('Columns')){$Columns='1,32,124'}
}elseif($Footprint){
    . "$PSScriptRoot/footprint.ps1"
    if(!$PSBoundParameters.ContainsKey('Shapes')){$Shapes='offset-cells,offset-band,indirect-cells,identity-cells'}
    if(!$PSBoundParameters.ContainsKey('Rows')){$Rows='64,1024'}
    if(!$PSBoundParameters.ContainsKey('Columns')){$Columns='1,128,512'}
}elseif($Carry){
    . "$PSScriptRoot/carry.ps1"
    if(!$PSBoundParameters.ContainsKey('Shapes')){$Shapes='carry-pass,carry-first,fold-first,fold-once'}
    if(!$PSBoundParameters.ContainsKey('Rows')){$Rows='64,1024'}
    if(!$PSBoundParameters.ContainsKey('Columns')){$Columns='16,512'}
}elseif($Gather){
    . "$PSScriptRoot/gather.ps1"
    if(!$PSBoundParameters.ContainsKey('Shapes')){$Shapes='match-ref,match-array,binary-array,index-array'}
    if(!$PSBoundParameters.ContainsKey('Rows')){$Rows='64,256,1024'}
    if(!$PSBoundParameters.ContainsKey('Columns')){$Columns='128,2048'}
}elseif($Names){
    . "$PSScriptRoot/names.ps1"
    if(!$PSBoundParameters.ContainsKey('Shapes')){$Shapes='chain,branch,both,gated'}
    if(!$PSBoundParameters.ContainsKey('Rows')){$Rows='4,32,128'}
    if(!$PSBoundParameters.ContainsKey('Columns')){$Columns='2,5,8'}
}elseif($Grouping){
    . "$PSScriptRoot/grouping.ps1"
    if(!$PSBoundParameters.ContainsKey('Shapes')){$Shapes='sum-first,sum-last,sum-switch'}
    if(!$PSBoundParameters.ContainsKey('Rows')){$Rows='32,128,512'}
    if(!$PSBoundParameters.ContainsKey('Columns')){$Columns='0,1024'}
}elseif($Criteria){
    . "$PSScriptRoot/criteria.ps1"
    if(!$PSBoundParameters.ContainsKey('Shapes')){$Shapes='count-eq,count-ne,counts-wild,counts-wild-k1'}
    if(!$PSBoundParameters.ContainsKey('Rows')){$Rows='16,64,256'}
    if(!$PSBoundParameters.ContainsKey('Columns')){$Columns='128,512,2048'}
}elseif($WholeAxis){
    . "$PSScriptRoot/span.ps1"
    if(!$PSBoundParameters.ContainsKey('Shapes')){$Shapes='row-sum,row-sum-after,row-rect,row-same'}
    if(!$PSBoundParameters.ContainsKey('Rows')){$Rows='64,256,1024'}
    if(!$PSBoundParameters.ContainsKey('Columns')){$Columns='64,512'}
}elseif($Interleave){
    . "$PSScriptRoot/interleave.ps1"
    if(!$PSBoundParameters.ContainsKey('Shapes')){$Shapes='sum-1,sum-all,match-1,match-all'}
    if(!$PSBoundParameters.ContainsKey('Rows')){$Rows='16,64,256'}
    if(!$PSBoundParameters.ContainsKey('Columns')){$Columns='256,4096'}
}elseif($Rank){
    . "$PSScriptRoot/rank.ps1"
    if(!$PSBoundParameters.ContainsKey('Shapes')){$Shapes='second,second-ref,second-direct,second-static'}
    if(!$PSBoundParameters.ContainsKey('Rows')){$Rows='64,128,256'}
    if(!$PSBoundParameters.ContainsKey('Columns')){$Columns='16,64'}
}elseif($Wave){
    . "$PSScriptRoot/wave.ps1"
    if(!$PSBoundParameters.ContainsKey('Shapes')){$Shapes='independent,anchor,tail,tail-up,blocked-tail'}
    if(!$PSBoundParameters.ContainsKey('Rows')){$Rows='8,32,64'}
    if(!$PSBoundParameters.ContainsKey('Columns')){$Columns='1,4'}
}elseif($LevelGrid){
    . "$PSScriptRoot/levels.ps1"
    if(!$PSBoundParameters.ContainsKey('Shapes')){$Shapes='mix-plain,mix-array,flat-array,deep-array'}
    if(!$PSBoundParameters.ContainsKey('Rows')){$Rows='64,256'}
    if(!$PSBoundParameters.ContainsKey('Columns')){$Columns='16,1024'}
}elseif($Choices){
    . "$PSScriptRoot/choices.ps1"
    if(!$PSBoundParameters.ContainsKey('Shapes')){$Shapes='choose-first,choose-last,choose-cycle,index-cycle,choose-scalar'}
    if(!$PSBoundParameters.ContainsKey('Rows')){$Rows='64,1024'}
    if(!$PSBoundParameters.ContainsKey('Columns')){$Columns='4,64'}
}elseif($LineScan){
    . "$PSScriptRoot/lines.ps1"
    if(!$PSBoundParameters.ContainsKey('Shapes')){$Shapes='row-hash-sum,col-hash-sum,row-inline-sum,col-inline-sum'}
    if(!$PSBoundParameters.ContainsKey('Rows')){$Rows='16,128'}
    if(!$PSBoundParameters.ContainsKey('Columns')){$Columns='16,256'}
}elseif($Occupancy){
    . "$PSScriptRoot/occupancy.ps1"
    if(!$PSBoundParameters.ContainsKey('Shapes')){$Shapes='dyn-sum-full,plain-sum-full,dyn-sum-gap,dyn-once-full'}
    if(!$PSBoundParameters.ContainsKey('Rows')){$Rows='8,64'}
    if(!$PSBoundParameters.ContainsKey('Columns')){$Columns='64,4096'}
}elseif($Fit){
    . "$PSScriptRoot/fit.ps1"
    if(!$PSBoundParameters.ContainsKey('Shapes')){$Shapes='linear-vector,forecast-vector,split-vector,linear-once'}
    if(!$PSBoundParameters.ContainsKey('Rows')){$Rows='16,128'}
    if(!$PSBoundParameters.ContainsKey('Columns')){$Columns='64,1024'}
}elseif($ArrayReach){
    . "$PSScriptRoot/reach.ps1"
    if(!$PSBoundParameters.ContainsKey('Shapes')){$Shapes='read-array-right,read-array-left,literal-array-right,read-array-right-once'}
    if(!$PSBoundParameters.ContainsKey('Rows')){$Rows='32,128'}
    if(!$PSBoundParameters.ContainsKey('Columns')){$Columns='4,32,128'}
}elseif($Implicit){
    . "$PSScriptRoot/implicit.ps1"
    if(!$PSBoundParameters.ContainsKey('Shapes')){$Shapes='legacy-live-right,point-live-right,index-live-right,legacy-live-right-trim'}
    if(!$PSBoundParameters.ContainsKey('Rows')){$Rows='16,128'}
    if(!$PSBoundParameters.ContainsKey('Columns')){$Columns='1,256'}
}elseif($Extract){
    . "$PSScriptRoot/extract.ps1"
    if(!$PSBoundParameters.ContainsKey('Shapes')){$Shapes='head-vector-v2,tail-vector-v2,tail-vector-v1,right-vector-v2,left-vector-v2'}
    if(!$PSBoundParameters.ContainsKey('Rows')){$Rows='16,128'}
    if(!$PSBoundParameters.ContainsKey('Columns')){$Columns='64,1024'}
}elseif($Records){
    . "$PSScriptRoot/records.ps1"
    if(!$PSBoundParameters.ContainsKey('Shapes')){$Shapes='field-first-wide,field-last-wide,whole-last-wide,address-last-wide'}
    if(!$PSBoundParameters.ContainsKey('Rows')){$Rows='16,128'}
    if(!$PSBoundParameters.ContainsKey('Columns')){$Columns='8,256'}
}elseif($Trials){
    . "$PSScriptRoot/trials.ps1"
    if(!$PSBoundParameters.ContainsKey('Shapes')){$Shapes='stack,separate,plain,plain-separate'}
    if(!$PSBoundParameters.ContainsKey('Rows')){$Rows='16,64'}
    if(!$PSBoundParameters.ContainsKey('Columns')){$Columns='1,4,16'}
}elseif($TextScan){
    . "$PSScriptRoot/textscan.ps1"
    if(!$PSBoundParameters.ContainsKey('Shapes')){$Shapes='search-last-vector-k16,find-last-vector-k16,search-skip-vector-k16'}
    if(!$PSBoundParameters.ContainsKey('Rows')){$Rows='8,32'}
    if(!$PSBoundParameters.ContainsKey('Columns')){$Columns='64,1024'}
}elseif($Calendar){
    . "$PSScriptRoot/calendar.ps1"
    if(!$PSBoundParameters.ContainsKey('Shapes')){$Shapes='work-weeks-cells,work-weeks-vector,jump-weeks-vector,net-weeks-vector'}
    if(!$PSBoundParameters.ContainsKey('Rows')){$Rows='16,128'}
    if(!$PSBoundParameters.ContainsKey('Columns')){$Columns='64,1024'}
}elseif($SheetRefs){
    . "$PSScriptRoot/tabs.ps1"
    if(!$PSBoundParameters.ContainsKey('Shapes')){$Shapes='direct-last-tail,indirect-first-tail,indirect-last-tail,text-last-tail,ref-last-tail'}
    if(!$PSBoundParameters.ContainsKey('Rows')){$Rows='16,256'}
    if(!$PSBoundParameters.ContainsKey('Columns')){$Columns='4,32'}
}elseif($Areas){
    . "$PSScriptRoot/areas.ps1"
    if(!$PSBoundParameters.ContainsKey('Shapes')){$Shapes='range-inline,list-inline,same-inline,one-inline,edge-inline'}
    if(!$PSBoundParameters.ContainsKey('Rows')){$Rows='8,32,128'}
    if(!$PSBoundParameters.ContainsKey('Columns')){$Columns='8,32,128'}
}elseif($Branches){
    . "$PSScriptRoot/branches.ps1"
    if(!$PSBoundParameters.ContainsKey('Shapes')){$Shapes='line-down,line-up,loop-down,loop-up,flip-down,flip-up'}
    if(!$PSBoundParameters.ContainsKey('Rows')){$Rows='16,64,256'}
    if(!$PSBoundParameters.ContainsKey('Columns')){$Columns='1,4'}
}elseif($Window){
    . "$PSScriptRoot/window.ps1"
    if(!$PSBoundParameters.ContainsKey('Shapes')){$Shapes='direct,growing,sliding,extent,extent-literals'}
    if(!$PSBoundParameters.ContainsKey('Rows')){$Rows='64,256,1024'}
    if(!$PSBoundParameters.ContainsKey('Columns')){$Columns='64,256,1024'}
}elseif($Lookup){
    . "$PSScriptRoot/lookup.ps1"
    if(!$PSBoundParameters.ContainsKey('Shapes')){$Shapes='match-plain,match-key,match-other,match-pipe'}
    if(!$PSBoundParameters.ContainsKey('Rows')){$Rows='16,64,256'}
    if(!$PSBoundParameters.ContainsKey('Columns')){$Columns='64,256,1024'}
}elseif($Slice){
    . "$PSScriptRoot/slice.ps1"
    if(!$PSBoundParameters.ContainsKey('Shapes')){$Shapes='direct,index,choose,take,filter,compact'}
    if(!$PSBoundParameters.ContainsKey('Rows')){$Rows='128,512,1024'}
    if(!$PSBoundParameters.ContainsKey('Columns')){$Columns='8,128,1024'}
}elseif($Unique){
    . "$PSScriptRoot/unique.ps1"
    if(!$PSBoundParameters.ContainsKey('Shapes')){$Shapes='latin,shadda,medial,id-only'}
    if(!$PSBoundParameters.ContainsKey('Rows')){$Rows='512,2048,8192'}
    if(!$PSBoundParameters.ContainsKey('Columns')){$Columns='1'}
}elseif($Aggregate){
    . "$PSScriptRoot/gaps.ps1"
    if(!$PSBoundParameters.ContainsKey('Shapes')){$Shapes='sum,zero,inside,split,average,extra-one'}
    if(!$PSBoundParameters.ContainsKey('Rows')){$Rows='128,512,2048'}
    if(!$PSBoundParameters.ContainsKey('Columns')){$Columns='128,512,2048'}
}
$points=foreach($shape in ($Shapes.Split(',')|Select-Object -Unique)){
    if($Roles){
        if($shape -cnotin $RoleShapes -and $shape -cnotmatch '^(twice|reverse)-(plain|marked|legacy)-k[1-9][0-9]{0,4}$'){
            throw "Unknown role shape $shape"
        }
    }elseif($Histogram){
        if($shape -cnotin $HistogramShapes){throw "Unknown histogram shape $shape"}
    }elseif($OrderStats){
        if($shape -cnotin $OrderShapes){throw "Unknown order statistic shape $shape"}
    }elseif($Captures){
        Test-CaptureShape $shape
    }elseif($Footprint){
        Test-FootprintShape $shape
    }elseif($Carry){
        Test-CarryShape $shape
    }elseif($Gather){
        if($shape -cnotin $GatherShapes){throw "Unknown gather shape $shape"}
    }elseif($Names){
        if($shape -cnotin $NameShapes){throw "Unknown names shape $shape"}
    }elseif($Grouping){
        if($shape -cnotin $GroupingShapes){throw "Unknown grouping shape $shape"}
    }elseif($Criteria){
        if($shape.StartsWith('product-')){Test-ProductShape $shape}
        elseif($shape -cnotin $CriteriaShapes){throw "Unknown criteria shape $shape"}
    }elseif($WholeAxis){
        if($shape -cnotin $SpanShapes){throw "Unknown span shape $shape"}
    }elseif($Interleave){
        if($shape -cnotin $InterleaveShapes){throw "Unknown interleave shape $shape"}
    }elseif($Rank){
        if($shape -clike 'screen-*'){Test-ScreenShape $shape}
        elseif($shape -cnotin $RankShapes){throw "Unknown rank shape $shape"}
    }elseif($Wave){
        if($shape -cnotin $WaveShapes){throw "Unknown wave shape $shape"}
    }elseif($LevelGrid){
        Test-LevelShape $shape
    }elseif($Choices){
        Test-ChoicesShape $shape
    }elseif($LineScan){
        Test-LineScanShape $shape
    }elseif($Occupancy){
        Test-OccupancyShape $shape
    }elseif($Fit){
        Test-FitShape $shape
    }elseif($ArrayReach){
        Test-ReachShape $shape
    }elseif($Implicit){
        Test-ImplicitShape $shape
    }elseif($Extract){
        Test-ExtractShape $shape
    }elseif($Records){
        Test-RecordShape $shape
    }elseif($Trials){
        if($shape -clike 'isolated-*'){Test-IsolatedShape $shape}
        elseif($shape -cnotin $TrialShapes){throw "Unknown trial shape $shape"}
    }elseif($TextScan){
        Test-TextScanShape $shape
    }elseif($Calendar){
        if($shape -cnotin $CalendarShapes){throw "Unknown calendar shape $shape"}
    }elseif($SheetRefs){
        if($shape -cnotin $TabShapes){throw "Unknown sheet reference shape $shape"}
    }elseif($Areas){
        if($shape -cnotin $AreaShapes -and $shape -cnotin $BandShapes -and
            $shape -cnotmatch '^(list|areas|first|idle)-(inline|named)-k[1-9][0-9]{0,3}$' -and
            $shape -cnotmatch '^(list|areas|first|last|idle|pick)-inline-tree$|^(list|areas|first|idle)-inline-k1-tree$' -and
            $shape -cnotmatch '^(list|areas|first|last|pick|direct|args|range)-inline-p[1-9][0-9]{0,2}$'){
            throw "Unknown area shape $shape"
        }
    }elseif($Branches){
        if($shape -clike 'link-*'){Test-LinkShape $shape}
        elseif($shape -cnotin $BranchShapes -and $shape -cnotin $JoinShapes){throw "Unknown branch shape $shape"}
    }elseif($Window){
        if($shape.StartsWith('pad-')){Test-PaddedWindow $shape}
        elseif($shape -cnotin $WindowShapes){throw "Unknown window shape $shape"}
    }elseif($Lookup){
        if($shape -cnotin $LookupShapes){throw "Unknown lookup shape $shape"}
    }elseif($Slice){
        if($shape -cnotin $SliceVariants){throw "Unknown slice variant $shape"}
    }elseif($Unique){
        if($shape -cnotin $UniqueVariants){throw "Unknown UNIQUE variant $shape"}
    }elseif($Aggregate){
        if($shape -cnotin $AggregateShapes -and $shape -cnotin $GapShapes){throw "Unknown aggregate shape $shape"}
    }elseif($shape -cnotin 'grid','spill','strips','resize','direct','index','hash'){throw "Unknown shape $shape"}
    foreach($c in ($Columns.Split(',')|ForEach-Object {[int]$_}|Sort-Object -Unique)){
        foreach($n in ($Rows.Split(',')|ForEach-Object {[int]$_}|Sort-Object -Unique)){
            if($Roles){
                if($shape -match '-k([0-9]+)$' -and ([int]$Matches[1] -lt 2 -or [int]$Matches[1] -gt $c)){
                    throw "Expected 2 through $c different keys"
                }
                if($n -lt 4 -or $n -gt 4096 -or $c -lt 4 -or $c -gt 65536 -or [long]$n*$c -gt 4194304){
                    throw "Invalid role sizes, $n readers and $c inputs"
                }
            }elseif($Histogram){
                $method=$shape.Split('-')[0]
                $limit=if($method -eq 'map'){4194304}elseif($method -in $HistogramCounters){16777216}else{268435456}
                if($shape -match '-k([0-9]+)$' -and [int]$Matches[1] -gt $n){throw "Period exceeds $n bins"}
                if($n -lt 3 -or $n -gt 32768 -or $c -lt 1 -or $c -gt 65536 -or [long]$n*$c -gt $limit){
                    throw "Invalid histogram sizes, $n bins and $c inputs"
                }
            }elseif($OrderStats){
                $limit=if($shape -clike 'sort-*-map'){262144}else{4200000}
                if($n -lt 2 -or $n -gt 4096 -or $c -le $n -or $c -gt 65537 -or [long]$n*$c -gt $limit){
                    throw "Invalid order statistic sizes, $n requests and $c inputs"
                }
                $divisor=if($shape.StartsWith('percent-')){$c-1}elseif($shape.StartsWith('exclusive-')){$c+1}else{1}
                if($divisor -band ($divisor-1)){throw 'Use a power-of-two denominator for exact percentile results'}
            }elseif($Captures){
                Test-CaptureSize $shape $n $c
            }elseif($Footprint){
                Test-FootprintSize $shape $n $c
            }elseif($Carry){
                Test-CarrySize $shape $n $c
            }elseif($Gather){
                if($n -lt 4 -or $n -gt 8192 -or $c -lt 4 -or $c -gt 32768 -or [long]$n*$c -gt 8388608){
                    throw "Invalid gather sizes, $n lookups in $c table rows"
                }
            }elseif($Names){
                if($shape -cin $TraceShapes){Test-TraceSize $shape $n $c}
                elseif($n -lt 4 -or $n -gt 2048 -or $c -lt 1 -or $c -gt 16 -or [long]$n*(1 -shl $c) -gt 262144){
                    throw "Invalid names sizes, $n readers and $c levels"
                }
                if($shape.StartsWith('at') -and [int]$shape.Substring(2) -gt $c){
                    throw "Helper $shape exceeds $c levels"
                }
            }elseif($Grouping){
                if($n -lt 4 -or $n -gt 4096 -or $c -lt 0 -or $c -gt 65536 -or [long]$n*($n+$c) -gt 16777216){
                    throw "Invalid grouping sizes, $n distinct keys and $c extra rows"
                }
            }elseif($Criteria){
                if($shape.StartsWith('product-')){Test-ProductSize $shape $n $c}
                elseif($n -lt 4 -or $n -gt 4096 -or $c -lt 4 -or $c -gt 32768 -or [long]$n*$c -gt 4194304){
                    throw "Invalid criteria sizes, $n readers of $c inputs"
                }
            }elseif($WholeAxis){
                if($n -lt 4 -or $n -gt 8192 -or $c -lt 1 -or $c -gt 4096 -or $n*$c -gt 8388608){
                    throw "Invalid span sizes, $n active and $c passive formulas"
                }
            }elseif($Interleave){
                if($n -lt 4 -or $n -gt 1024 -or $c -lt 4 -or $c -gt 32768 -or $n*$c -gt 4194304){
                    throw "Invalid interleave sizes, $n readers and $c inputs"
                }
            }elseif($Rank){
                $max=if($shape -cin $ReadShapes -or $shape.EndsWith('-calc')){256}else{16384}
                if($shape -clike 'screen-*'){Test-ScreenSize $shape $n $c}
                elseif($n -lt 4 -or $n -gt $max -or $c -lt 1 -or $c -gt $n){
                    throw "Invalid rank sizes, $n rows and groups of $c"
                }
            }elseif($Wave){
                if($c -lt 1 -or $c -gt 4096 -or $n -lt 1 -or $n -gt 256 -or $n*$c -lt 4 -or
                    $n*$c -gt 4096 -or $n*$n*$c -gt 131072){
                    throw "Invalid wave sizes, $c chains of depth $n"
                }
            }elseif($LevelGrid){
                Test-LevelSize $shape $n $c
            }elseif($Choices){
                Test-ChoicesSize $shape $n $c
            }elseif($LineScan){
                Test-LineScanSize $shape $n $c
            }elseif($Occupancy){
                Test-OccupancySize $shape $n $c
            }elseif($Fit){
                Test-FitSize $shape $n $c
            }elseif($ArrayReach){
                Test-ReachSize $shape $n $c
            }elseif($Implicit){
                Test-ImplicitSize $shape $n $c
            }elseif($Extract){
                Test-ExtractSize $shape $n $c
            }elseif($Records){
                Test-RecordSize $shape $n $c
            }elseif($Trials){
                Test-TrialSize $shape $n $c
            }elseif($TextScan){
                Test-TextScanSize $shape $n $c
            }elseif($Calendar){
                $list=$shape.Split('-')[1] -in $CalendarLists
                $extra=if($shape.Split('-')[1] -in $CalendarEdges){$n}else{0}
                $max=if($list){32768}else{131072}
                $limit=if($list){1048576}else{8388608}
                $holidays=if($shape -match '-h([0-9]+)$'){[int]$Matches[1]}else{0}
                # Excel can slow down sharply when both the offset and the list grow.
                if($n -lt 4 -or $n -gt 8192 -or $c -lt 1 -or $c -gt $max -or [long]$n*($c+$extra) -gt $limit -or
                    [long]$n*$holidays -gt 1048576 -or [long]$n*$c*$holidays -gt 536870912){
                    throw "Invalid calendar sizes, $n queries and $c inputs"
                }
            }elseif($SheetRefs){
                if($shape -match '-at([0-9]+)$' -and [int]$Matches[1] -gt $c){throw "Position exceeds $c data sheets"}
                if($n -lt 4 -or $n -gt 8192 -or $c -lt 2 -or $c -gt 192 -or [long]$n*$c -gt 262144){
                    throw "Invalid sheet reference sizes, $n readers and $c data sheets"
                }
            }elseif($Areas){
                if($shape -cin $BandShapes -and ($c -gt 64 -or $n*[math]::Pow($c,4) -gt 67108864)){
                    throw "Too many pairs of areas, $n readers and $c bands"
                }
                if($shape -match '-k([0-9]+)$' -and $c%([int]$Matches[1])){throw "The period must divide $c"}
                $blocks=$shape -match '-p([0-9]+)$'
                $limit=if($blocks){2097152}else{65536}
                $max=if($blocks){
                    $parts=[int]$Matches[1]
                    if($parts -lt 2 -or $parts -gt 240 -or $c%$parts -or [long]$n*$parts -gt 65536){
                        throw "Expected 2 to 240 equal blocks and at most 65536 reader and block pairs"
                    }
                    32768
                }elseif($shape -match '^(list|areas|first|last|idle|range|pick|direct)-inline'){1024}
                elseif($shape -match '^(list|areas|first|last|idle|range|pick|direct)-named'){512}else{240}
                if($n -lt 4 -or $n -gt 2048 -or $c -lt 2 -or $c -gt $max -or [long]$n*$c -gt $limit){
                    throw "Invalid area sizes, $n readers and $c inputs"
                }
            }elseif($Branches){
                if($shape -clike 'link-*'){Test-LinkDepth $shape $n $c}
                if($shape -cin $JoinShapes){
                    if($shape -match '-span([0-9]+)$' -and [int]$Matches[1] -gt $c){throw 'Span exceeds summary count'}
                    if($c -lt 1 -or $c -gt 4096 -or $n -lt 3 -or $n -gt 8192 -or [long]$n*$c -gt 1048576 -or
                        [long]$n*$n*$c -gt 8388608){
                        throw "Invalid join sizes, $c readers of $n sources"
                    }
                }elseif($c -lt 1 -or $c -gt 4096 -or $n -lt 2 -or $n -gt 8192 -or [long]$n*$c -gt 16384 -or $n*$c -lt 4){
                    throw "Invalid branch sizes, $c chains of depth $n"
                }
            }elseif($Window){
                if($shape.StartsWith('pad-')){Test-PaddedWindowSize $shape $n $c}
                if($c -lt 1 -or $c -gt 4096 -or $n -lt 4 -or $n -gt 4096 -or [long]$n*$c -gt 4194304){
                    throw "Invalid window sizes, $n readers of width $c"
                }
            }elseif($Lookup){
                if($c -lt 4 -or $c -gt 16384 -or $n -lt 4 -or $n -gt 8192 -or [long]$n*$c -gt 1048576){
                    throw "Invalid lookup sizes, $n readers of $c keys"
                }
            }elseif($Slice){
                if($c -lt 2 -or $c -gt 8192 -or $n -lt 4 -or $n -gt 8192 -or [long]$n*$c -gt 2097152){
                    throw "Invalid slice sizes, $n results from $c source lines"
                }
            }elseif($Unique){
                if($c -lt 1 -or $c -gt 64 -or $n -lt 4 -or $n -gt 8192 -or [long]$n*$n*$c -gt 67108864){
                    throw "Invalid UNIQUE sizes, $n distinct IDs and $c copies"
                }
                if($shape.StartsWith('once-') -and $c -ne 1){throw 'Exactly-once variants need one copy'}
                if($shape.StartsWith('paired-') -and $c -ne 2){throw 'Paired variants need two copies'}
            }elseif($Aggregate){
                if($shape -cin $GapShapes){
                    $half=$shape -match '-(packed|alternating)$'
                    $budget=if($half){1048576}else{8388608}
                    if($n -lt 4 -or $n -gt 8192 -or $c -lt 130 -or $c -gt 65536 -or
                        ($half -and $c%2) -or [long]$n*$c -gt $budget -or
                        ($shape -match '-row' -and $c -gt 16382) -or ($shape -match '-box' -and $c%16)){
                        throw "Invalid gap sizes, $n readers of $c inputs"
                    }
                }
                $limit=if($shape -match '-(aligned|below)$'){8192*8192}else{32000000}
                if($c -lt 4 -or $c -gt 100000 -or $n -lt 4 -or $n -gt 100000 -or [long]$n*$c -gt $limit){
                    throw "Invalid aggregate sizes, $n readers of $c inputs"
                }
            }else{
                if($c -lt 1 -or $c -gt 1024 -or $n -lt 4 -or [long]$n*$c -gt 1000000){throw "Invalid dimensions $n x $c"}
                if($shape -in 'direct','index','hash' -and $c -lt 2){throw "$shape needs at least two columns"}
            }
            [pscustomobject]@{shape=$shape;rows=$n;cols=$c}
        }
    }
}
$null=New-Item -ItemType Directory -Path $Out
$meta=[ordered]@{revision=(git rev-parse HEAD);exe_sha256=(Get-FileHash -LiteralPath $exe).Hash
    started=[datetime]::UtcNow.ToString('O');shapes=$Shapes;rows=$Rows;columns=$Columns
    threads=$Threads;runs=$Runs;seconds=$Seconds;private_mib=$PrivateMiB;excel=[bool]$Excel;aggregate=[bool]$Aggregate;unique=[bool]$Unique;slice=[bool]$Slice
    lookup=[bool]$Lookup;levelGrid=[bool]$LevelGrid;choices=[bool]$Choices;lineScan=[bool]$LineScan;occupancy=[bool]$Occupancy;fit=[bool]$Fit;arrayReach=[bool]$ArrayReach;implicit=[bool]$Implicit;extract=[bool]$Extract;records=[bool]$Records;trials=[bool]$Trials;textScan=[bool]$TextScan;calendar=[bool]$Calendar;sheetRefs=[bool]$SheetRefs;areas=[bool]$Areas;branches=[bool]$Branches;window=[bool]$Window;wave=[bool]$Wave;rank=[bool]$Rank;interleave=[bool]$Interleave;span=[bool]$WholeAxis;roles=[bool]$Roles;criteria=[bool]$Criteria;grouping=[bool]$Grouping;histogram=[bool]$Histogram;orderStats=[bool]$OrderStats;captures=[bool]$Captures;footprint=[bool]$Footprint;carry=[bool]$Carry;gather=[bool]$Gather;names=[bool]$Names;cpu=$env:PROCESSOR_IDENTIFIER;logical_cores=[Environment]::ProcessorCount;units='microseconds'}
$meta|ConvertTo-Json|Set-Content -LiteralPath "$Out/meta.json"
$jobs=[Collections.Generic.List[object]]::new()
$blocked=@{}
function Invoke-ScalePoint($Job){
    $psi=[Diagnostics.ProcessStartInfo]::new($exe)
    $psi.UseShellExecute=$false
    $psi.CreateNoWindow=$true
    $psi.RedirectStandardOutput=$true
    $psi.RedirectStandardError=$true
    if($Job.outputs){
        if($Job.roles){New-RoleBook $Job $template}
        elseif($Job.histogram){New-HistogramBook $Job $template}
        elseif($Job.orderStats){New-OrderBook $Job $template}
        elseif($Job.captures){New-CaptureBook $Job $template}
        elseif($Job.footprint){New-FootprintBook $Job $template}
        elseif($Job.carry){New-CarryBook $Job $template}
        elseif($Job.gather){New-GatherBook $Job $template}
        elseif($Job.names){New-NamesBook $Job $template}
        elseif($Job.grouping){New-GroupingBook $Job $template}
        elseif($Job.criteria){New-CriteriaBook $Job}
        elseif($Job.span){New-SpanBook $Job}
        elseif($Job.interleave){New-InterleaveBook $Job $template}
        elseif($Job.rank){New-RankBook $Job $template}
        elseif($Job.wave){New-WaveBook $Job $template}
        elseif($Job.levelGrid){New-LevelBook $Job $template}
        elseif($Job.choices){New-ChoicesBook $Job $template}
        elseif($Job.lineScan){New-LineScanBook $Job $template}
        elseif($Job.occupancy){New-OccupancyBook $Job $template}
        elseif($Job.fit){New-FitBook $Job $template}
        elseif($Job.arrayReach){New-ReachBook $Job $template}
        elseif($Job.implicit){New-ImplicitBook $Job $template}
        elseif($Job.extract){New-ExtractBook $Job $template}
        elseif($Job.records){New-RecordBook $Job $template}
        elseif($Job.trials -and $Job.shape -clike 'isolated-*'){New-IsolatedBook $Job $template}
        elseif($Job.trials){New-TrialBook $Job}
        elseif($Job.textScan){New-TextScanBook $Job $template}
        elseif($Job.calendar){New-CalendarBook $Job $template}
        elseif($Job.sheetRefs){New-TabBook $Job $template}
        elseif($Job.areas){New-AreaBook $Job}
        elseif($Job.branches){New-BranchBook $Job}
        elseif($Job.window){New-WindowBook $Job}
        elseif($Job.slice){New-SliceBook $Job $template}
        elseif($Job.unique){New-UniqueBook $Job $template}
        elseif($Job.lookup){New-LookupBook $Job}
        elseif($Job.shape -cin $GapShapes){New-GapBook $Job}
        else{New-AggregateBook $Job}
        $arguments='bench','--one-growth','--fixture',$Job.path,'--shape','fan','--rung',$Job.outputs,'--threads',$Threads
        if($Job.levelGrid -or $Job.choices -or $Job.lineScan -or $Job.occupancy -or $Job.fit -or $Job.arrayReach -or $Job.implicit -or $Job.extract -or $Job.records -or $Job.trials -or $Job.textScan -or $Job.calendar -or $Job.sheetRefs -or $Job.areas -or $Job.branches -or $Job.window -or $Job.wave -or $Job.rank -or $Job.interleave -or $Job.span -or $Job.roles -or $Job.criteria -or $Job.grouping -or $Job.histogram -or $Job.orderStats -or $Job.captures -or $Job.footprint -or $Job.carry -or $Job.gather -or $Job.names){$arguments+='--edit-cycle'}
    }else{
        $arguments='bench','--surface',$Job.shape,$Job.rows,$Job.cols,$Threads,$Job.path
    }
    foreach($v in $arguments){$psi.ArgumentList.Add([string]$v)}
    $clock=[Diagnostics.Stopwatch]::StartNew()
    $p=[Diagnostics.Process]::Start($psi)
    try {
        $stdout=$p.StandardOutput.ReadToEndAsync()
        $stderr=$p.StandardError.ReadToEndAsync()
        while(!$p.WaitForExit(80)){
            $p.Refresh()
            if($clock.Elapsed.TotalSeconds -gt $Seconds){throw "Exceeded $Seconds seconds"}
            if($p.PrivateMemorySize64 -gt $PrivateMiB*1MB){throw "Exceeded $PrivateMiB MiB private memory"}
        }
        if($clock.Elapsed.TotalSeconds -gt $Seconds){throw "Exceeded $Seconds seconds"}
        if($p.ExitCode){throw "Exit $($p.ExitCode) $($stderr.Result)"}
        if($Job.outputs){
            $v=Read-FanPoint $Job $stdout.Result $Threads
        }else{
            $v=$stdout.Result|ConvertFrom-Json
            if($v.shape -ne $Job.shape -or $v.rows -ne $Job.rows -or $v.cols -ne $Job.cols){throw 'Unexpected runner output'}
        }
        if($v.peak_private_bytes -gt $PrivateMiB*1MB){throw 'Peak exceeded memory budget'}
        return $v
    } finally {
        if(!$p.HasExited){$p.Kill($true);$p.WaitForExit()}
        $p.Dispose()
    }
}
$spillNames=$Names -and ($points.shape|Where-Object {$_ -in $NameArrayShapes})
$spillTabs=$SheetRefs -and ($points.shape|Where-Object {$_ -match '^(map|once)-'})
$spillRecords=$Records -and ($points.shape|Where-Object {$_.Split('-')[0] -in $RecordSpill})
$spillText=($Extract -or $TextScan) -and ($points.shape|Where-Object {$_ -notmatch '-cells-'})
$spillCalendar=$Calendar -and ($points.shape|Where-Object {$_ -notmatch '-cells'})
$spillReach=$ArrayReach -and ($points.shape|Where-Object {$_ -match '-(array|one|stack|tile[0-9]+|lower)-|-spill[0-9]'})
$spillImplicit=$Implicit -and ($points.shape|Where-Object {$_ -match "^(marked-|[a-z]+-spill-)"})
$spillLevels=$LevelGrid -and ($points.shape|Where-Object {$_ -match "-(array|one|spill)(-|$)"})
if(($Trials -and ($points.shape -clike 'isolated-*')) -or $Occupancy -or $LineScan -or $Choices -or $Fit -or $spillReach -or $spillLevels -or $spillImplicit -or $spillRecords -or $spillText -or $spillCalendar -or $spillNames -or $spillTabs -or $Roles -or $Histogram -or $OrderStats -or $Captures -or $Footprint -or $Carry -or $Gather -or $Grouping -or $Unique -or $Slice -or $Wave -or $Rank -or $Interleave){
    $template=Join-Path $Out 'template.xlsx'
    $null=Invoke-ScalePoint @{shape='spill';rows=4;cols=1;path=$template}
}
$failed=$false
foreach($sample in 1..$Runs){
    foreach($point in $points){
        $key="$($point.shape)-$($point.cols)"
        $stem="$key-$($point.rows)-$sample"
        $job=[ordered]@{shape=$point.shape;cols=$point.cols;rows=$point.rows;sample=$sample;path="$Out/$stem.xlsx"}
        if($Aggregate){$job.aggregate=$true}
        if($Lookup){$job.lookup=$true}
        if($families.Count){$job.outputs=$point.rows}
        if($WholeAxis){$job.span=$true}
        if($LevelGrid){
            $job.levelGrid=$true
            if($point.shape -clike 'route-*'){
                $job.outputs=$point.rows*$point.cols+1
                $job.helpers=[int]$point.shape.Contains('-cold')
                $job.anchors=$job.outputs+1-$job.helpers
            }else{
                $job.outputs=$point.rows+$point.cols
                $job.anchors=4*$point.rows+$point.cols
            }
        }
        if($Choices){
            $job.choices=$true
            $job.anchors=if($point.shape -like 'cells-*'){$point.rows}else{1}
        }
        if($LineScan){
            $job.lineScan=$true
            if($point.shape -clike 'list-*'){
                $job.anchors=if($point.shape -match '-(once|map)-'){1}else{$point.rows}
                $job.helpers=[int]($point.shape -match '-rule-')
            }elseif($point.shape -clike 'fact-*'){
                $job.anchors=Get-FactCount $point.shape $point.rows $point.cols
            }elseif($point.shape -match '^(probe|chain)-'){
                $job.helpers=$job.optional=(Get-LineCount $point.shape)+[int]$point.shape.StartsWith('chain-')
                $job.anchors=$point.rows+1
            }else{
                $job.helpers=$job.optional=[int]($point.shape -match '-(hash|range)-')
                $job.anchors=$(if($point.shape.Contains('-cells')){$point.rows}else{1})+[int]($point.shape -match '-(live|bounded)-')
            }
        }
        if($Occupancy){
            $job.occupancy=$true
            $job.helpers=$job.optional=$point.rows
            $job.anchors=$point.rows+(Get-OccupancyLayout $point.shape).drivers
        }
        if($Fit){
            $job.fit=$true
            $job.anchors=if($point.shape -like '*-cells*'){$point.rows}else{1}
        }
        if($ArrayReach){
            $job.arrayReach=$true
            # C2 checks both helper ranges. A dynamic array can also invalidate this check.
            $job.optional=[int]($point.shape -match '-(array|one|stack|tile[0-9]+|lower)-|-spill[0-9]')
            $reach=Get-ReachLayout $point.shape $point.cols
            $job.anchors=$point.rows+[int]$reach.once
            $job.helpers=$point.cols+2+[int]$reach.formula
        }
        if($Implicit){
            $job.implicit=$true
            Set-ImplicitCounts $job
        }
        if($Extract){
            $job.extract=$true
            $job.anchors=if($point.shape -match '-cells-'){$point.rows}else{1}
            if($point.shape.EndsWith('-live')){$job.anchors++}
        }
        if($Records){
            $job.records=$true
            $job.anchors=if($point.shape.Split('-')[0] -in $RecordSpill){1}else{$point.rows}
            if($point.shape -match '-live-'){$job.anchors++}
        }
        if($Trials -and $point.shape -clike 'isolated-*'){
            $job.trials=$true
            $job.outputs=(Get-IsolatedRows $point.shape $point.rows)+$point.cols
            $job.anchors=1+$point.cols+[int]($point.shape -match '-spill-')
            $job.helpers=$point.cols+(Get-IsolatedHeaders $point.shape $point.cols)
        }elseif($Trials){
            $job.trials=$true
            $layout=Get-TrialLayout $point.shape
            $depth=Get-TrialDepth $point.shape
            $headers=switch($layout){
                { $_ -in $TrialStacks -or $_ -in 'column','copy-column' } {$point.cols}
                { $_ -in 'row','copy-row' } {[int]($point.rows/$point.cols)}
                default {1}
            }
            $job.anchors=2*$point.rows+$headers
            if($layout -eq 'link'){$job.anchors++}
            $job.helpers=if($depth){$depth+1}elseif($layout -in $TrialHelpers){$point.cols}else{0}
            if($layout -in $TrialStacks){
                $passive=$point.cols-(Get-ActiveTables $layout $point.cols)
                $job.helpers=[int]($passive*(1+$point.rows/$point.cols))
                $job.anchors-=$job.helpers
            }
        }
        if($TextScan){
            $job.textScan=$true
            $job.anchors=if($point.shape -match '-cells-'){$point.rows}else{1}
            if($point.shape -notmatch '-static-'){$job.anchors++}
            if($point.shape -match '-(toggle|reverse|grow|shrink)-'){$job.anchors++}
        }
        if($Calendar){
            $job.calendar=$true
            $job.anchors=if($point.shape -match '-cells'){$point.rows}else{1}
            if($point.shape.Split('-')[1] -in $CalendarLive){$job.anchors++}
        }
        if($SheetRefs){
            $job.sheetRefs=$true
            $job.anchors=if($point.shape.StartsWith('shared-')){$point.rows+1}
                elseif($point.shape -match '^(map|once)-'){1}else{$point.rows}
            if($point.shape -match '-(live|start|finish)-'){$job.anchors++}
            if($point.shape -match '-(parallel|chain|reverse)-'){$job.anchors+=$point.cols}
        }
        if($Areas){$job.areas=$true}
        if($Roles){$job.roles=$true}
        if($Criteria){$job.criteria=$true}
        if($Grouping){$job.grouping=$true}
        if($Histogram){
            $job.histogram=$true
            $job.outputs++
        }
        if($OrderStats){
            $job.orderStats=$true
            $job.anchors=if($point.shape.EndsWith('-cells')){$point.rows}else{1}
        }
        if($Captures){
            $job.captures=$true
            if($point.shape -match '^(fold|sum)-'){$job.outputs=4}
        }
        if($Footprint){$job.footprint=$true}
        if($Carry){$job.carry=$true;$job.outputs=Get-CarryOutputs $point.shape $point.rows $point.cols}
        if($Gather){$job.gather=$true}
        if($Names){
            $job.names=$true
            $job.nameSpill=$point.shape -in $NameArrayShapes
            if($point.shape -cin $TraceShapes){
                $job.anchors=[int][Math]::Ceiling($point.rows/(Get-TraceBlock $point.shape $point.rows))
            }
        }
        if($Branches){
            $job.branches=$true
            if($point.shape -cin $JoinShapes){$job.outputs+=$point.cols}else{$job.outputs*=$point.cols}
            if($point.shape -clike 'link-*'){$job.outputs+=Get-LinkPadding $point.shape}
        }
        if($Window){$job.window=$true;$job.outputs+=$point.cols}
        if($Wave){$job.wave=$true;$job.outputs*=$point.cols}
        if($Interleave){
            $job.interleave=$true
            if($point.shape.Split('-')[1] -in 'side','halfway','below'){$job.outputs*=2}
        }
        if($Rank){
            $job.rank=$true
            $job.anchors=if($point.shape.EndsWith('-calc') -or $point.shape -eq 'pre-at'){1+$point.rows}
                elseif($point.shape -match '^(swap|fixed)'){1+2*$point.cols}
                elseif($point.shape -clike 'screen-*'){1+(Get-ScreenSpills $point.shape)}
                elseif($point.shape -cin $ReadShapes){1+$point.cols}
                else{1}
        }
        if($Unique){$job.unique=$true}
        if($Slice){$job.slice=$true}
        if($blocked.ContainsKey($key) -and $point.rows -ge $blocked[$key]){
            $job.reason='Skipped after smaller or equal point failed'
            $job|ConvertTo-Json -Compress|Add-Content "$Out/failures.jsonl"
            continue
        }
        try {
            $value=Invoke-ScalePoint $job
            $value|Add-Member -NotePropertyName sample -NotePropertyValue $sample
            $value|ConvertTo-Json -Depth 6 -Compress|Add-Content "$Out/dna.jsonl"
            $job.hash=(Get-FileHash -LiteralPath $job.path).Hash
            $jobs.Add($job)
            Write-Verbose "Verified $stem"
        } catch {
            $failed=$true
            $blocked[$key]=$job.rows
            $job.reason=$_.Exception.Message
            $job|ConvertTo-Json -Compress|Add-Content "$Out/failures.jsonl"
            Write-Warning "$stem $($job.reason)"
        }
    }
}
if(!$jobs.Count){throw "No successful points. See $Out/failures.jsonl"}
ConvertTo-Json -InputObject $jobs -Depth 5|Set-Content "$Out/jobs.json"
if($Excel){
    $previous=$env:DNACALC_EXCEL_SESSION
    $dismiss=$env:DNACALC_EXCEL_DISMISS_CATALOG_ERROR
    try {
        # The desktop guard matches this exact string in Excel's native command line.
        $env:DNACALC_EXCEL_SESSION=Join-Path $Out 'session'
        $env:DNACALC_EXCEL_DISMISS_CATALOG_ERROR='1'
        $command=@'
& {
    $ErrorActionPreference='Stop'
    $folder=Split-Path $env:DNACALC_EXCEL_SESSION
    try {
        $params=@{Folder=$folder}|ConvertTo-Json -Compress
        & tools/excel-session/submit.ps1 -Script (Resolve-Path tools/scale-suite/excel.ps1).Path -Parameters $params -Environment 'engine:scale' -TimeoutSeconds 900 -FreshRequired -LeakEvery 1000000
    } finally {
        & tools/excel-session/submit.ps1 -Stop
    }
}
'@
        & pwsh -NoProfile -File tools/excel-session/on-private-desktop.ps1 -Command $command -Log "$Out/job.log" -GuardOut "$Out/guard.json" -SessionRoot $env:DNACALC_EXCEL_SESSION -DesktopName ("DnaScale"+[guid]::NewGuid().ToString('N'))
        if($LASTEXITCODE){throw "Excel session failed. See $Out/job.log"}
        $guard=Get-Content "$Out/guard.json" -Raw|ConvertFrom-Json
        if($guard.exit -or $guard.findings -or $guard.foreground_hits -or $guard.visible_on_user_desktop -or !$guard.owned_pids){throw 'Excel guard failed'}
        $ok=if(Test-Path "$Out/excel.jsonl"){@(Get-Content "$Out/excel.jsonl").Count}else{0}
        $errors=if(Test-Path "$Out/excel-errors.jsonl"){@(Get-Content "$Out/excel-errors.jsonl").Count}else{0}
        if($ok+$errors -ne $jobs.Count){throw 'Incomplete Excel results'}
    } finally {
        $env:DNACALC_EXCEL_SESSION=$previous
        $env:DNACALC_EXCEL_DISMISS_CATALOG_ERROR=$dismiss
    }
}
& "$PSScriptRoot/report.ps1" -Folder $Out
if($failed -or (Test-Path "$Out/excel-errors.jsonl")){throw "Partial run. Review failures in $Out"}
