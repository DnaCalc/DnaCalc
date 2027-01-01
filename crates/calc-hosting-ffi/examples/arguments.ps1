# Arguments by name and by position in one call: those without a name take the places that the names leave, as for any command of
# PowerShell.
Import-Module DnaCalc

"IF: $(Invoke-DnaFunction IF $true 175 3), $(Invoke-DnaFunction IF -logical_test $true 175 3), $(Invoke-DnaFunction IF $true -value_if_false 3 175)"
"IF with its middle left to a place: $(Invoke-DnaFunction IF -value_if_false 3 -logical_test $true 175)"
"SUM: $(Invoke-DnaFunction SUM -number1 3 175), $(Invoke-DnaFunction SUM -number2 3 175 1000)"
"POWER: $(Invoke-DnaFunction POWER -number 2 3), $(Invoke-DnaFunction POWER -power 3 2)"
"a place left out: $(Invoke-DnaFunction ROUND -num_digits 1), $(Invoke-DnaFunction XLOOKUP z @('a', 'b') @(1, 2) -if_not_found none)"
"from the pipeline: $(1, 2, 4 | Invoke-DnaFunction LARGE -k 1), $(1, 2, 4 | Invoke-DnaFunction SUM -number1 10), $(1, 2, 4 | Invoke-DnaFunction LARGE 3)"
