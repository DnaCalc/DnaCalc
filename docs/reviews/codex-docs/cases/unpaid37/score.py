"""Use the loan guide's rate rule with a missing-score check."""
from dnacalc import Engine

with Engine() as engine:
    @engine.function
    def RATE_FOR(score: float):
        return 0.0925 if score >= 700 else 0.115

    @engine.function
    def RATE_CHECK(score: float | None):
        if score is None:
            return "Review"
        return 0.0925 if score >= 700 else 0.115

    book=engine.new_workbook()
    book["A1:E1"]=[["Score","Original","Optional","Original PMT","Optional PMT"]]
    book["A2:A4"]=["712",712,None]
    for j in (2,3,4):
        book[f"B{j}"]=f'=IF(ISBLANK(A{j}),"Review",RATE_FOR(A{j}))'
        book[f"C{j}"]=f"=RATE_CHECK(A{j})"
        for src,dest in [("B","D"),("C","E")]:
            book[dest+str(j)]=f'=IF({src}{j}="Review","Review",PMT({src}{j}/12,240,-250000))'
        print(book[f"A{j}:E{j}"])
    print(type(engine.failure).__name__,engine.failure)
    book.save("scores.xlsx")
