# A1 is the sole possible overlap. Vary the union of populated row
# offsets across the other factors without changing the product.
function Test-ProductShape($Shape){
    if($Shape -cnotmatch '^product-(pack|spread|stack|repeat|group([1-9][0-9]{0,2}))-k([1-9][0-9]{0,2})(-last)?(-zero|-text)?$'){
        throw "Unknown product shape $Shape"
    }
    $k=[int]$Matches[3]
    $g=[int]$Matches[2]
    if($k -lt 2 -or $k -gt 254 -or ($g -and ($g -ge $k -or $g -eq 1 -or $k%$g))){
        throw "Invalid product factors $Shape"
    }
}

function Test-ProductSize($Shape,[int]$N,[int]$M){
    Test-ProductShape $Shape
    $k=[int]$Shape.Split('-')[2].Substring(1)
    if($N -lt 4 -or $N -gt 4096 -or $M -lt 4 -or $M -gt 32768 -or $M%$k -or
        [long]$N*$M -gt 4194304 -or [long]$N*$M*$k -gt 16777216){
        throw "Invalid product sizes $Shape, $N readers of $M inputs"
    }
}

function New-ProductBook($Job){
    $n=[int]$Job.rows
    $m=[int]$Job.cols
    $shape=$Job.shape
    Test-ProductSize $shape $n $m
    $kind=$shape.Split('-')[1]
    $k=[int]$shape.Split('-')[2].Substring(1)
    $width=switch -Regex ($kind){
        '^pack$' {$k}
        '^group' {[int]($k/[int]$kind.Substring(5))}
        default {1}
    }
    $height=if($kind -in 'stack','repeat'){$m}else{[int]($m/$k)}
    $sourceRows=1+[int]($m/$width)
    $endRow=$m+1
    $letters=@(for($j=0;$j -lt $k;$j++){
        if($kind -eq 'repeat' -and $j -gt 0){'D'}else{Get-ScaleColumn ($j+3)}
    })
    $ranges=foreach($col in $letters){'$'+$col+'$1:$'+$col+'$'+$endRow}
    $mask='$A$1:$A$'+$endRow
    $terms=if($shape.Contains('-last')){$ranges+@($mask)}else{@($mask)+$ranges}
    $formula='SUMPRODUCT('+($terms -join ',')+')+ROW()'
    $tail=if($shape.EndsWith('-text')){'" t="inlineStr"><is><t>x</t></is></c>'}
          elseif($shape.EndsWith('-zero')){'"><v>0</v></c>'}
          else{'"><v>1</v></c>'}
    Write-FanBook $Job {
        param($xml)
        for($i=1;$i -le [Math]::Max($n,$endRow);$i++){
            if($i -gt $n -and $i -gt $sourceRows -and $i -ne $endRow){continue}
            $null=$xml.Append('<row r="'+$i+'">')
            if($i -eq 1){$null=$xml.Append('<c r="A1"><v>1</v></c>')}
            if($i -le $n){$null=$xml.Append('<c r="B'+$i+'"><f>'+$formula+'</f></c>')}
            if($i -eq 1){
                $count=if($kind -eq 'repeat'){2}else{$k}
                for($j=0;$j -lt $count;$j++){
                    $null=$xml.Append('<c r="'+$letters[$j]+'1"><v>1</v></c>')
                }
            }elseif($i -le $sourceRows){
                $first=[int][Math]::Floor(($i-2)/$height)*$width
                for($j=$first;$j -lt $first+$width;$j++){
                    $null=$xml.Append('<c r="'+$letters[$j]+$i+$tail)
                }
            }
            # Keep the used extent fixed even when the ranges end in blanks.
            if($i -eq $endRow){$null=$xml.Append('<c r="ZZ'+$i+'"><v>1</v></c>')}
            $null=$xml.Append('</row>')
        }
    }
}
