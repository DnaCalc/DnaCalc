# Compare the same function arguments by position, by name and with one named slot.
param([string] $Module = 'DnaCalc', [string] $Folder = 'target')
$ErrorActionPreference = 'Stop'
Import-Module $Module
foreach ($price in 175, 92) {
    $positional = Invoke-DnaFunction IF $true $price 3
    $named = Invoke-DnaFunction IF -logical_test $true -value_if_true $price -value_if_false 3
    $last = Invoke-DnaFunction IF $true $price -value_if_false 3
    $first = Invoke-DnaFunction IF -logical_test $true $price 3
    "IF $price : positional $positional; named $named; last named $last; first named $first"
    if ($positional -ne $price -or $named -ne $price -or $last -ne $price) { throw 'IF control failed' }
    $sum = Invoke-DnaFunction SUM -number1 3 $price
    $both = Invoke-DnaFunction SUM -number1 3 -number2 $price
    "SUM $price : named $both; first named $sum"
    if ($both -ne (3 + $price)) { throw 'SUM control failed' }
    if ($first -ne $price -or $sum -ne $both) { $wrong = $true }
}
if ($wrong) { throw 'Naming the first argument silently dropped another value.' }
