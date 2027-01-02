. "$PSScriptRoot/join-text.ps1"
# Read a short piece of one shared string. M counts UTF-16 code units.
function Test-ExtractShape($Shape){
    if($Shape -clike 'join-*'){Test-JoinTextShape $Shape;return}
    if($Shape -cnotmatch '^(left|right|rightb|short|head|tail|midb|len|lenb|empty|past|walk|back|at([0-9]|[1-9][0-9]|100))-(cells|vector|map|once)-v[12](-(pair|single|wide|live))?$'){
        throw "Unknown extraction shape $Shape"
    }
    $op,$form,$version,$kind=$Shape.Split('-')
    if(($form -eq 'once' -and $op -in 'walk','back') -or
       ($form -eq 'vector' -and ($op -in 'len','lenb' -or $kind -eq 'live')) -or
       ($kind -eq 'live' -and $op -notin 'left','right','head','tail') -or
       ($kind -and ($op -in 'walk','back','midb','rightb','lenb' -or $op.StartsWith('at')))){
        throw "Unsupported extraction combination $Shape"
    }
}

function Test-ExtractSize($Shape,$N,$M){
    if($Shape -clike 'join-*'){Test-JoinTextSize $Shape $N $M;return}
    if($N -lt 4 -or $N -gt 16384 -or $M -lt 8 -or $M -gt 32767 -or [long]$N*$M -gt 33554432){
        throw "Invalid extraction sizes, $N readers of $M units"
    }
}

function New-ExtractBook($Job,$Template){
    if($Job.shape -clike 'join-*'){New-JoinTextBook $Job $Template;return}
    $n=$Job.rows
    $m=$Job.cols
    $op,$form,$version,$kind=$Job.shape.Split('-')
    $v2=$version -eq 'v2'
    $ext=if($v2){
        '<extLst><ext uri="{D14903EA-33C4-47F7-8F05-3474C54BE107}" xmlns:xlwcv="http://schemas.microsoft.com/office/spreadsheetml/2024/workbookCompatibilityVersion"><xlwcv:version setVersion="2"/></ext></extLst>'
    }else{''}
    $seq="_xlfn.SEQUENCE($n)"
    $i=switch($form){'cells' {'ROW()'} 'map' {'_xlpm.idx'} default {$seq}}
    $a=if($form -eq 'vector'){'($A$1+0*'+$i+')'}else{'$A$1'}
    $live=$kind -eq 'live'
    $length=$m
    if($live){
        # Only this helper reads A1. Each consumer must observe the replacement.
        $sourceCells='<c r="C1"><f>CHAR(64+$A$1)&amp;$D$1&amp;CHAR(64+$A$1)</f></c>'+
            '<c r="D1" t="inlineStr"><is><t>'+('x'*($m-2))+'</t></is></c>'
        $a='1'
    }else{
        if($op -in 'walk','back' -or $op.StartsWith('at')){
            $word=('AB'*[int][math]::Ceiling($m/2)).Substring(0,$m)
        }else{
            $pairs=switch($kind){'pair' {[int][math]::Floor(($m-4)/2)} 'single' {1} default {0}}
            $pad=if($kind -eq 'wide'){[string][char]0x4E2D}else{'x'}
            $word='AB'+([char]::ConvertFromUtf32(0x1F600)*$pairs)+($pad*($m-4-2*$pairs))+'BA'
            if($v2){$length-=$pairs}
        }
        $sourceCells='<c r="C1" t="inlineStr"><is><t>'+$word+'</t></is></c>'
    }
    $src='$C$1'
    $end=$length+1
    $answer=switch($op){
        'left'   {"CODE(RIGHT(LEFT($src,$a),1))-64"}
        'right'  {"CODE(RIGHT($src,$a))-64"}
        'rightb' {"CODE(RIGHTB($src,$a))-64"}
        'short'  {"LEN(RIGHT($src,$a-1))+1"}
        'head'   {"CODE(MID($src,$a,1))-64"}
        'tail'   {"CODE(MID($src,$end-$a,1))-64"}
        'midb'   {"CODE(MIDB($src,$end-$a,1))-64"}
        'len'    {"LEN($src)-$length+$a"}
        'lenb'   {"LENB($src)-$length+$a"}
        'empty'  {"LEN(MID($src,$end-$a,0))+$a"}
        'past'   {"LEN(MID($src,$length+$a,1))+$a"}
        {$_ -in 'walk','back'} {
            $p='MOD('+ $i+'-1,'+($m-1)+')'
            if($op -eq 'back'){$p=[string]($m-2)+'-'+$p}
            # Undo the alternating A/B phase at an odd offset.
            "MOD(CODE(MID($src,$p+$a,1))-65+$p,2)+1"
        }
        {$_ -like 'at*'} {
            $offset=2*[int][math]::Floor(($m-2)*[int]$op.Substring(2)/200)
            "CODE(MID($src,$offset+$a,1))-64"
        }
    }
    $expr="$answer+$i"
    if($form -eq 'map'){$expr="_xlfn.MAP($seq,_xlfn.LAMBDA(_xlpm.idx,$expr))"}
    $cells=$form -eq 'cells'
    $rows=if($cells){$n}else{1}
    $metadata=if(!$cells){$Template}
    Write-FanBook $Job {
        param($xml)
        for($r=1;$r -le $rows;$r++){
            $null=$xml.Append('<row r="'+$r+'">')
            if($r -eq 1){$null=$xml.Append('<c r="A1"><v>1</v></c>')}
            if($cells){$null=$xml.Append('<c r="B'+$r+'"><f>'+$expr+'</f></c>')}
            else{$null=$xml.Append('<c r="B1" cm="1"><f t="array" ref="B1">'+$expr+'</f></c>')}
            if($r -eq 1){$null=$xml.Append($sourceCells)}
            $null=$xml.Append('</row>')
        }
    } $ext @() $metadata
}
