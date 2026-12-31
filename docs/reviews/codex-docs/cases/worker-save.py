from concurrent.futures import ThreadPoolExecutor
import dnacalc

def attempt(fn):
    try:
        fn()
        return "returned"
    except dnacalc.ExcelError as exc:
        return str(exc)

for close in ("neither", "book", "engine"):
    name = close + ".xlsx"
    with dnacalc.Engine() as engine:
        book = engine.new_workbook()
        book["A1"] = 100
        book.save(name)
        book["A1"] = 250

        def finish():
            print(close, "worker save", attempt(lambda: book.save(name)))
            if close != "neither":
                print("worker close", attempt(book.close if close == "book" else engine.close))

        with ThreadPoolExecutor(max_workers=1) as pool:
            pool.submit(finish).result()
        print("owner save", attempt(lambda: book.save(name)))
    with dnacalc.Engine() as check:
        print("on disk", check.open_workbook(name)["A1"])
