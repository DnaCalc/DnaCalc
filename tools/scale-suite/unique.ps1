# In every case B1 spills the distinct numeric IDs plus A1. The fan oracle
# checks B1:Bn, even when the deduplicated table contains text as well.
$UniqueVariants='latin','shadda','medial','medial-first','ligature','expanded',
    'text-shadda','text-medial','axis-shadda','axis-medial','once-shadda','once-medial','id-only',
    'paired-shadda','paired-medial','paired-expanded','paired-ligature','paired-distinct'

function New-UniqueBook($Job,$Template){
    $n=[int]$Job.rows
    $length=$n*$Job.cols
    $variant=$Job.shape
    $paired=$variant.StartsWith('paired-')
    $tag=switch ($variant.Replace('paired-','')){
        'latin'     {'A'}
        'ligature'  {[string][char]0xFC60}
        'expanded'  {[string][char]0x064E+[char]0x0651}
        default     {if($variant.EndsWith('shadda')){[string][char]0x0651}else{[string][char]0xFE7D}}
    }
    if($paired){
        # With two copies, equality of the two spellings determines the last group.
        $marks=if($variant -in 'paired-ligature','paired-expanded'){[string][char]0x064E+[char]0x0651}else{[string][char]0x0651}
        $other='a'+$marks+'b'
        $tag=if($variant -eq 'paired-distinct'){'c'+$tag+'b'}else{'a'+$tag+'b'}
    }
    $special=if($variant -eq 'medial-first'){1}else{$n}
    $textFirst=$variant.StartsWith('text-')
    $area='C1:D'+$length
    $formula=if($paired){
        # Encode the group count in every output, so both a missing and an
        # extra group fail the same exact checks, including after reopening.
        $expected=if($variant -eq 'paired-distinct'){$n+1}else{$n}
        '_xlfn.SEQUENCE('+$n+',1,ROWS(_xlfn.UNIQUE('+$area+'))-'+$expected+'+1)'
    }elseif($variant -eq 'id-only'){
        '_xlfn.UNIQUE(C1:C'+$length+')'
    }elseif($variant.StartsWith('axis-')){
        'TRANSPOSE(INDEX(_xlfn.UNIQUE(TRANSPOSE('+$area+'),TRUE),1,0))'
    }elseif($variant.StartsWith('once-')){
        'INDEX(_xlfn.UNIQUE('+$area+',FALSE,TRUE),0,1)'
    }elseif($textFirst){
        'INDEX(_xlfn.UNIQUE('+$area+'),0,2)'
    }else{
        'INDEX(_xlfn.UNIQUE('+$area+'),0,1)'
    }

    Write-SpillBook $Job $Template $formula {
        param($writer,$anchor)
        for($r=1;$r -le $length;$r++){
            $id=1+(($r-1)%$n)
            $label=if($id -ne $special){'B'}elseif($paired -and $r -le $n){$other}else{$tag}
            $writer.Write('<row r="'+$r+'">')
            if($r -eq 1){
                $writer.Write($anchor)
            }
            $number='"><v>'+$id+'</v></c>'
            $text='" t="inlineStr"><is><t>'+$label+'</t></is></c>'
            if($textFirst){$writer.Write('<c r="C'+$r+$text+'<c r="D'+$r+$number)}
            else{$writer.Write('<c r="C'+$r+$number+'<c r="D'+$r+$text)}
            $writer.Write('</row>')
        }
    }
}
