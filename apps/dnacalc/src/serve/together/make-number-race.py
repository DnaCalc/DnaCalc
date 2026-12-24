"""Makes number-race.xlsx, the workbook of `dnacalc serve --game`: python make-number-race.py. Needs openpyxl."""
import pathlib
from openpyxl import Workbook
from openpyxl.formatting.rule import FormulaRule
from openpyxl.styles import Alignment, Border, Font, PatternFill, Side
from openpyxl.worksheet.formula import ArrayFormula

book = Workbook()
race = book.active
race.title = "Race"
deal, rules, rounds, game = (book.create_sheet(name) for name in ("Deal", "Rules", "Rounds", "Game"))

def array(sheet, at, text):
    sheet[at] = ArrayFormula(at, text)

# Game: what the program writes.
for row, (label, value) in enumerate([("Round", 0), ("State", "wait"), ("Day", 1), ("Of the match", "")], 1):
    game.cell(row, 1, label)
    game.cell(row, 2, value)

# Deal: the round's number decides everything on it.
deal["A1"] = "Random numbers"
deal["A2"] = "=MOD(Game!B3*1009+Game!B1*7919+17,2147483646)+1"
for row in range(3, 32):
    deal[f"A{row}"] = f"=MOD(16807*A{row - 1},2147483647)"
deal["B1"] = "Tiles"
deal["B2"] = "=INDEX({25,50,75,100},MOD(A5,4)+1)"
deal["B3"] = "=INDEX({25,50,75,100},MOD(MOD(A5,4)+1+MOD(A7,3),4)+1)"
for row, source in zip(range(4, 8), (9, 11, 13, 15)):
    deal[f"B{row}"] = f"=MOD(A{source},9)+2"
deal["C1"], deal["D1"], deal["E1"] = "Ways to a target", "The way", "Order"
b, c, s, t, u, v = "B2", "B3", "B4", "B5", "B6", "B7"
ways = [
    (f"=({b}+{s})*{t}+{u}", f'="("&{b}&"+"&{s}&")*"&{t}&"+"&{u}'),
    (f"={b}*{s}-{c}+{t}", f'={b}&"*"&{s}&"-"&{c}&"+"&{t}'),
    (f"={b}*{s}+{t}*{u}", f'={b}&"*"&{s}&"+"&{t}&"*"&{u}'),
    (f"=({c}-{s})*{t}+{u}-{v}", f'="("&{c}&"-"&{s}&")*"&{t}&"+"&{u}&"-"&{v}'),
    (f"={b}*{t}+{c}-{u}", f'={b}&"*"&{t}&"+"&{c}&"-"&{u}'),
    (f"=({b}+{c})*{s}-{t}*{u}", f'="("&{b}&"+"&{c}&")*"&{s}&"-"&{t}&"*"&{u}'),
    (f"={c}*{u}+{v}-{s}", f'={c}&"*"&{u}&"+"&{v}&"-"&{s}'),
    (f"={b}*{v}+{c}+{t}", f'={b}&"*"&{v}&"+"&{c}&"+"&{t}'),
]
for row, (value, words) in enumerate(ways, 2):
    deal[f"C{row}"], deal[f"D{row}"], deal[f"E{row}"] = value, words, f"=A{row + 18}"
deal["G1"], deal["G2"] = "Target", None
array(deal, "G2", "=INDEX(_xlfn._xlws.SORT(_xlfn._xlws.FILTER(CHOOSE({1,2,3},E2:E9,C2:C9,D2:D9),(C2:C9>100)*(C2:C9<1000))),1,2)")
array(deal, "G3", "=INDEX(_xlfn._xlws.SORT(_xlfn._xlws.FILTER(CHOOSE({1,2,3},E2:E9,C2:C9,D2:D9),(C2:C9>100)*(C2:C9<1000))),1,3)")

# Rounds: the points of each round that is over.
for column, label in enumerate(["Round", "Seat 1", "Seat 2", "Seat 3", "Seat 4", "Seat 5", "Seat 6", "Target"], 1):
    rounds.cell(1, column, label)

# Rules: is each answer a formula over the tiles, each at most once?
rules["A1"], rules["B1"] = "The formula", "What is left without tiles and signs"
rules["C1"] = "Verdict"
for seat in range(6):
    row, at = seat + 2, f"Race!C{seat + 10}"
    rules[f"A{row}"] = f'=IFERROR(SUBSTITUTE(UPPER(_xlfn.FORMULATEXT({at})),"$",""),"")'
    array(rules, f"B{row}",
          f'=_xlfn.REDUCE(A{row},{{"C5","D5","E5","F5","G5","H5"}},_xlfn.LAMBDA(_xlpm.a,_xlpm.x,SUBSTITUTE(_xlpm.a,_xlpm.x,"",1)))')
    array(rules, f"D{row}",
          f'=_xlfn.REDUCE(B{row},{{"=","+","-","*","/","(",")"," "}},_xlfn.LAMBDA(_xlpm.a,_xlpm.x,SUBSTITUTE(_xlpm.a,_xlpm.x,"")))')
    array(rules, f"C{row}",
          f'=IF({at}="","",IF(A{row}="","start with =",IF(D{row}="",IF(ISNUMBER({at}),"ok","no number"),'
          f'IF(SUM(--ISNUMBER(SEARCH({{"C5","D5","E5","F5","G5","H5"}},D{row})))>0,"a tile only once","only tiles and + - * /"))))')
rules["D1"] = "Then without signs"

# Race: the table everybody sits at.
ink, quiet, line = "FF1F2933", "FF7B8794", "FFD9E2EC"
fill = lambda colour: PatternFill("solid", fgColor=colour)
centre = Alignment(horizontal="center", vertical="center")
race.sheet_view.showGridLines = False
for column, width in zip("ABCDEFGHIJKL", (2.5, 17, 13, 13, 13, 13, 13, 24, 3, 14, 3, 13)):
    race.column_dimensions[column].width = width
for row, height in {1: 8, 2: 30, 3: 16, 4: 17, 5: 48, 6: 10, 7: 24, 8: 10, 9: 20, **{row: 27 for row in range(10, 16)}, 16: 12}.items():
    race.row_dimensions[row].height = height
race["B2"] = "Make the number"
race["B2"].font = Font(size=20, bold=True, color=ink)
race["B4"], race["J4"], race["L4"] = "Tiles", "Target", "Seconds"
race["B5"] = '=IF(Game!B2="wait","",IF(Game!B2="over","Match over","Round "&Game!B4))'
race["B5"].font = Font(size=11, bold=True, color=quiet)
race["B5"].alignment = Alignment(vertical="center")
for index, column in enumerate("CDEFGH"):
    cell = race[f"{column}5"]
    cell.value = f'=IF(Game!B2="wait","?",Deal!B{index + 2})'
    cell.font = Font(size=22, bold=True, color="FFFFFFFF")
    cell.fill = fill("FF1864AB" if index < 2 else "FF1C7ED6")
    cell.alignment = centre
    cell.border = Border(left=Side("thick", color="FFFFFFFF"), right=Side("thick", color="FFFFFFFF"))
race["J5"] = '=IF(Game!B2="wait","?",Deal!G2)'
race["J5"].fill, race["J5"].font, race["J5"].alignment = fill("FF212529"), Font(size=24, bold=True, color="FFFFD43B"), centre
race["L5"] = 0
race["L5"].fill, race["L5"].font, race["L5"].alignment = fill("FFF1F3F5"), Font(size=24, bold=True, color=ink), centre
race["B7"] = ('=IF(Game!B2="play","Make "&J5&" from the tiles: a formula with + - * / and brackets, each tile at most once.",'
              'IF(Game!B2="pause","Time! One way was "&Deal!G3&" = "&J5&". Next round in a moment.",'
              'IF(Game!B2="over","One way was "&Deal!G3&" = "&J5&". Winner: "&INDEX(B10:B15,MATCH(MAX(G10:G15),G10:G15,0))&"! Type go for another match.",'
              '"Everybody here? Then somebody types go in the box on the right.")))')
race["B7"].font = Font(size=12, color=ink)
race["B7"].alignment = Alignment(vertical="center")
race["L7"].fill, race["L7"].alignment = fill("FFFFF3BF"), centre
race["L7"].border = Border(*(Side("thin", color="FFF08C00"),) * 4)
race["J7"].font = Font(color=quiet)
for column, label in zip("BCDEFGH", ("Player", "Your formula", "Away", "Seconds left", "This round", "Total", "Verdict")):
    cell = race[f"{column}9"]
    cell.value, cell.font = label, Font(bold=True, color=quiet)
    cell.alignment = Alignment(horizontal="left" if column in "BH" else "center", vertical="center")
    cell.border = Border(bottom=Side("medium", color=ink))
for cell in ("B4", "J4", "L4"):
    race[cell].font = Font(color=quiet, bold=True)
    race[cell].alignment = Alignment(horizontal="left" if cell == "B4" else "center")
for seat in range(6):
    row = seat + 10
    race[f"D{row}"] = f'=IF(Rules!C{seat + 2}="ok",ABS(C{row}-$J$5),"")'
    # The nearest answer has the points, and the earlier one of two as near. Ten for the number itself.
    race[f"F{row}"] = (f'=IF(D{row}="","",IF(AND(D{row}=MIN($D$10:$D$15),COUNTIFS($D$10:$D$15,D{row},$E$10:$E$15,">"&E{row})=0),'
                       f'IF(D{row}=0,10,IF(D{row}<=5,7,IF(D{row}<=10,5,1))),IF(D{row}=0,5,0)))')
    race[f"G{row}"] = f'=IF(B{row}="","",SUM(Rounds!{"BCDEFG"[seat]}2:{"BCDEFG"[seat]}6)+IF(Game!$B$2="play",N(F{row}),0))'
    race[f"H{row}"] = f'=IF(Rules!C{seat + 2}="ok",IF(D{row}=0,"Exactly!",D{row}&" away"),Rules!C{seat + 2})'
    for column in "BCDEFGH":
        cell = race[f"{column}{row}"]
        cell.font = Font(size=12, bold=column in "BG", color=ink)
        cell.alignment = Alignment(horizontal="left" if column in "BH" else "center", vertical="center")
        cell.border = Border(bottom=Side("thin", color=line))
    race[f"C{row}"].fill = fill("FFFFF9DB")
    race[f"C{row}"].font = Font(size=14, bold=True, color=ink)
race.conditional_formatting.add("B10:H15", FormulaRule(formula=['AND($D10<>"",$D10=0)'], fill=PatternFill(bgColor="FFC3FAE8")))
race.conditional_formatting.add("L5", FormulaRule(formula=['AND(Game!$B$2="play",$L$5<=12)'], fill=PatternFill(bgColor="FFFFC9C9")))
race["B17"] = "Everything here is a formula you can look at: Deal makes the round, Rules checks the moves. Only the clock, the names and the round's number are typed in."
race["B17"].font = Font(size=9, italic=True, color=quiet)
book.save(pathlib.Path(__file__).with_name("number-race.xlsx"))
