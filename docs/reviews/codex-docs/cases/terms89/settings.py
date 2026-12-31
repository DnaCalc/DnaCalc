from dnacalc import Engine
from dnacalc.functions import Functions, PMT, VALUE, DATE
for locale in ["de-DE","it-IT","es-ES","da-DK","nl-NL","pt-BR","en-US"]:
    code = "#,##0" if locale == "en-US" else "#.##0"
    with Engine(locale=locale,excel_version=2609) as engine, Functions(locale=locale,excel_version=2609) as calc:
        print(locale,engine.DATE(10000,0,31),calc.DATE(10000,0,31),DATE(10000,0,31))
        count = 0
        for principal in range(10000,1000000,10000):
            label = engine.TEXT(principal,code)
            assert engine.VALUE(label) == calc.VALUE(label) == principal
            assert engine.PMT(0.0925/12,240,label) == calc.PMT(0.0925/12,240,label) == PMT(0.0925/12,240,principal)
            if VALUE(label)!=principal:
                assert VALUE(label)*1000 == principal
                assert PMT(0.0925/12,240,label) == PMT(0.0925/12,240,principal/1000)
                count += 1
        print(locale,count,"smaller payments of 99")
