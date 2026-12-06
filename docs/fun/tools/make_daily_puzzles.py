"""Build docs/fun/daily-puzzles.json: the content of the daily "What does Excel say?" puzzle (dc-vyvpr).

    py -3 docs/fun/tools/make_daily_puzzles.py            (from the repository root, Touchstone broker running)

Every formula below is asked of Excel through Touchstone (one sheet case per dozen formulas, each formula
entered by Formula2 in its own cell). The answer written to the file is what Excel returned: its type, its
value and, for a number, its binary64 bits. The answer text authored here (`say`) must equal Excel's value as
shown with 15 significant digits, and no wrong option may equal it; otherwise nothing is written. SUPPORT
lists the other formulas the explanations quote, checked in the same way.

Rules for a puzzle: one formula with no cell references; not one of the ten in what-does-excel-say.js; the
value must not depend on the date, the regional settings or the language of Excel (no TODAY or RAND, no text
that holds a decimal or thousands separator, a date, a currency or the words TRUE and FALSE, no date or time
letters and no space in a TEXT format code, no code-page characters).
"""
import json
import struct
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools" / "excel-service" / "touchstone"))
import client  # noqa: E402
import protocol  # noqa: E402

OUT = ROOT / "docs" / "fun" / "daily-puzzles.json"
QUIZ = ROOT / "docs" / "fun" / "what-does-excel-say.js"

# (tier, topic, formula, question, say, [three wrong answers], explanation)
N, P, E = "newcomer", "practitioner", "expert"
PUZZLES = [
    (N, "coercion", '=1+TRUE', "Can you add TRUE to a number?", '2', ['1', '#VALUE!', 'TRUE'],
     "In arithmetic TRUE counts as 1 and FALSE as 0, so 1+TRUE is 2."),
    (N, "coercion", '="5"*2', "One side is text. Does the multiplication work?", '10', ['"55"', '#VALUE!', '52'],
     "An arithmetic operator converts text that looks like a number, so the text \"5\" becomes the number 5."),
    (N, "text", '="abc"="ABC"', "Does capitalisation matter to the = operator?", 'TRUE', ['FALSE', '#VALUE!', '0'],
     "The = operator ignores case when it compares text. Use EXACT for a case-sensitive test."),
    (N, "coercion", '=1&2', "What does & do with two numbers?", '"12"', ['3', '12', '#VALUE!'],
     "& joins text, so both numbers are turned into text first. The result is the text \"12\", not the number 12."),
    (N, "text", '=SUBSTITUTE("Banana","A","x")', "Which letters get replaced?", '"Banana"', ['"Bxnxnx"', '"bxnxnx"', '#VALUE!'],
     "SUBSTITUTE is case-sensitive and Banana has no capital A, so nothing is replaced. With \"a\" the answer is \"Bxnxnx\"."),
    (N, "let-lambda", '=LAMBDA(x,x+1)(1)', "A LAMBDA followed by (1). What comes out?", '2', ['#NAME?', '#CALC!', '1'],
     "A LAMBDA can be called on the spot by putting its arguments in brackets after it. Here x is 1, so the answer is 2."),
    (N, "errors", '=SQRT(-4)', "What is the square root of a negative number?", '#NUM!', ['-2', '2', '#VALUE!'],
     "Worksheet numbers are real numbers only. A calculation with no real answer returns #NUM!."),
    (N, "dates", '=DATE(2000,1,1)', "What value does Excel store for 1 January 2000?", '36526', ['36525', '2000', '946684800'],
     "A date is a count of days, and only the cell format makes it look like a date. 1 January 2000 is day 36526 of Excel's calendar."),
    (N, "dates", '=DAY(DATE(2023,2,31))', "February has no 31st. What does DATE do?", '3', ['31', '28', '#VALUE!'],
     "DATE does not reject a day past the end of the month; it rolls over. 31 February 2023 becomes 3 March 2023."),
    (N, "dates", '=MONTH(DATE(2023,13,1))', "Which month is month 13?", '1', ['13', '12', '#NUM!'],
     "Month 13 rolls into the next year: DATE(2023,13,1) is 1 January 2024."),
    (N, "coercion", '=IF(-1,"yes","no")', "Is -1 true or false?", '"yes"', ['"no"', '#VALUE!', '-1'],
     "As a condition, every number except 0 is TRUE, negative numbers included. Only 0 is FALSE."),
    (N, "coercion", '=TRUE=1', "Is TRUE equal to 1?", 'FALSE', ['TRUE', '#VALUE!', '1'],
     "A comparison does not convert types, so a boolean never equals a number. Arithmetic does convert: 1+TRUE is 2."),
    (N, "numbers", '=INT(-3.5)', "Which way does INT round a negative number?", '-4', ['-3', '3', '-3.5'],
     "INT rounds down, toward negative infinity, not toward zero. TRUNC(-3.5) is -3."),
    (N, "coercion", '=LEFT(12345,2)', "LEFT of a number: what type is the result?", '"12"', ['12', '#VALUE!', '12345'],
     "Text functions turn a number into text first and return text. The text \"12\" still works in arithmetic: =LEFT(12345,2)+1 is 13."),
    (N, "text", '=ISBLANK("")', "Is an empty text blank?", 'FALSE', ['TRUE', '#VALUE!', '0'],
     "Empty text is still text. Only something with no value at all is blank."),
    (N, "coercion", '="10"<"9"', "Both sides are in quotes. Is \"10\" less than \"9\"?", 'TRUE', ['FALSE', '#VALUE!', '1'],
     "Both sides are text, so they are compared character by character, and \"1\" comes before \"9\". As numbers, 10<9 is FALSE."),
    (N, "coercion", '=SUM(1,"2",TRUE)', "What does SUM make of text and TRUE typed as arguments?", '4', ['1', '3', '#VALUE!'],
     "Text and booleans typed straight into SUM's arguments are converted: \"2\" counts as 2 and TRUE as 1."),
    (N, "numbers", '=LEN(1.50)', "How long is 1.50?", '3', ['4', '2', '#VALUE!'],
     "The number is 1.5 however it was typed; the trailing zero is not stored. As text it has three characters."),
    (N, "coercion", '=NOT(5)', "What is the opposite of 5?", 'FALSE', ['TRUE', '-5', '#VALUE!'],
     "5 is not zero, so as a logical value it is TRUE, and NOT turns that into FALSE."),
    (N, "lookup", '=MATCH("b",{"a","B","c"},0)', "The list has a capital B. Does an exact match find \"b\"?", '2', ['#N/A', '1', '0'],
     "Lookups ignore case, so \"b\" matches \"B\". MATCH returns a position counted from 1."),
    (N, "text", '=FIND("s","Success")', "Where is the first s?", '6', ['1', '7', '#VALUE!'],
     "FIND is case-sensitive, so it skips the capital S and finds the first small s at position 6. SEARCH ignores case and gives 1."),
    (N, "dates", '=HOUR(0.5)', "What hour is 0.5?", '12', ['0', '5', '30'],
     "A time is a fraction of a day. Half a day is 12:00 noon."),
    (N, "text-format", '=TEXT(5,"000")', "What does the format code 000 do to 5?", '"005"', ['"5"', '"500"', '5'],
     "Each 0 in a format code is a digit that is always shown, so the number is padded to three digits. The result is text."),
    (N, "errors", '=IF(TRUE,1,1/0)', "One branch divides by zero. Does it matter?", '1', ['#DIV/0!', '0', 'TRUE'],
     "IF calculates only the branch it takes. The division by zero is never evaluated."),
    (N, "let-lambda", '=LET(x,2,y,x+1,x*y)', "What does this LET return?", '6', ['4', '5', '#NAME?'],
     "LET names values in order, and a later name can use an earlier one: x is 2, y is 3, and the last argument is the result."),
    (N, "coercion", '=""+1', "What is empty text plus 1?", '#VALUE!', ['1', '0', '"1"'],
     "Empty text is text that does not look like a number, so arithmetic on it fails. It is not treated as zero."),
    (N, "errors", '=IF(FALSE,"x")', "The condition fails and there is no third argument. What is returned?", 'FALSE', ['0', '""', '#N/A'],
     "With the third argument left out, IF returns FALSE when the condition fails, not an empty cell."),
    (N, "dates", '=DAY(EDATE(DATE(2024,1,31),1))', "One month after 31 January 2024 is which day of the month?", '29', ['31', '2', '1'],
     "EDATE moves by whole months and stops at the last day of a shorter month: one month after 31 January 2024 is 29 February 2024."),
    (N, "numbers", '=LOG(100)', "LOG with no base. Which logarithm is it?", '2', ['4.60517018598809', '10', '#VALUE!'],
     "LOG without a base uses base 10. The natural logarithm is LN."),
    (N, "text", '=TRIM("  a   b  ")', "What is left after TRIM?", '"a b"', ['"a   b"', '"ab"', '"  a b  "'],
     "TRIM removes the spaces at both ends and also reduces each run of spaces inside the text to one."),

    (P, "arrays", '=TEXTJOIN(",",,{1,2}&{"a";"b"})', "A row joined to a column. What comes out?", '"1a,2a,1b,2b"',
     ['"1a,2b"', '"1a,1b,2a,2b"', '#VALUE!'],
     "A row combined with a column broadcasts to a 2 by 2 grid of every pair. TEXTJOIN reads that grid row by row."),
    (P, "coercion", '=IF("yes","y","n")', "Is the text \"yes\" true?", '#VALUE!', ['"y"', '"n"', '#NAME?'],
     "IF needs a logical value or a number as its condition. Text such as \"yes\" is not treated as true; it is an error."),
    (P, "precision", '=0.1+0.2=0.3', "The classic floating-point test. What does Excel say?", 'TRUE', ['FALSE', '#VALUE!', '0.3'],
     "In binary64, 0.1+0.2 is 0.30000000000000004, and most languages say that is not 0.3. "
     "Excel's comparison operators compare numbers rounded to 15 significant digits."),
    (P, "let-lambda", '=LET(x,5,x+LET(x,2,x))', "The inner LET reuses the name x. What is the result?", '7', ['10', '4', '#NAME?'],
     "An inner LET may define a name again. Inside it x is 2; outside it x is still 5."),
    (P, "text", '=PROPER("o\'neil mcdonald")', "How proper is PROPER?", '"O\'Neil Mcdonald"',
     ['"O\'neil Mcdonald"', '"O\'Neil McDonald"', '"O\'neil McDonald"'],
     "PROPER capitalises each letter that follows a character that is not a letter, and lowers the rest. "
     "The apostrophe gives Neil a capital; nothing gives Donald one."),
    (P, "lookup", '=VLOOKUP(1,{1,2;3,4},3)', "The table has two columns and the formula asks for the third.", '#REF!', ['#N/A', '#VALUE!', '2'],
     "The key 1 is found, but the table has only two columns. A column past the table's edge is #REF!, not #N/A."),
    (P, "errors", '=0^0', "What is zero to the power zero?", '#NUM!', ['1', '0', '#DIV/0!'],
     "Most programming languages define 0 to the power 0 as 1. Excel returns #NUM!."),
    (P, "dates", '=YEAR(DATE(24,1,1))', "Which year is year 24?", '1924', ['2024', '24', '#NUM!'],
     "DATE adds 1900 to any year below 1900, so year 24 is 1924. It does not guess a century."),
    (P, "dates", '=DAY(DATE(2024,3,0))', "What is day 0 of March 2024?", '29', ['1', '0', '#NUM!'],
     "Day 0 of a month is the last day of the month before, and 2024 is a leap year. DATE(y,m+1,0) is a way to find a month's end."),
    (P, "dates", '=TIME(25,0,0)', "What is 25 o'clock?", '0.0416666666666667', ['1.04166666666667', '#NUM!', '25'],
     "TIME returns only a time of day, so 25 hours wraps round to 1:00, which is 1/24 of a day."),
    (P, "text-format", '=TEXT(-5,"0;(0)")', "A format code with two sections, given a negative number.", '"(5)"', ['"-5"', '"-(5)"', '"5"'],
     "Semicolons split a format code into sections: positive first, negative second. "
     "The negative section shows the number without its sign, so the brackets are all that mark it."),
    (P, "text-format", '=TEXT("abc","0")', "A number format applied to text.", '"abc"', ['#VALUE!', '"0"', '""'],
     "A number format applies only to numbers. TEXT passes text that is not a number through unchanged."),
    (P, "text-format", '=TEXT(1234,"0E+0")', "Scientific format with single zeros.", '"1E+3"', ['"1.234E+3"', '"1E+03"', '"1234E+0"'],
     "The code has one digit before E and no decimal places, so the mantissa is rounded to 1. "
     "The exponent gets as many digits as the code has zeros after E+: with \"0E+00\" the answer is \"1E+03\"."),
    (P, "coercion", '=TRUE>1000000', "Is TRUE more than a million?", 'TRUE', ['FALSE', '#VALUE!', '1'],
     "Comparing different types never fails: every number sorts below every text, and every text below FALSE and TRUE. "
     "So TRUE is greater than any number."),
    (P, "errors", '=#N/A=#N/A', "Is #N/A equal to #N/A?", '#N/A', ['TRUE', 'FALSE', '#VALUE!'],
     "An error in an operand of an operator becomes the result. You cannot test for an error with =; use ISNA or ISERROR."),
    (P, "errors", '=IFNA(1/0,"x")', "Does IFNA catch a division by zero?", '#DIV/0!', ['"x"', '0', '#N/A'],
     "IFNA catches #N/A only. Every other error passes straight through."),
    (P, "errors", '=OR(TRUE,1/0)', "The first argument is already TRUE. Does the second matter?", '#DIV/0!', ['TRUE', 'FALSE', '#VALUE!'],
     "OR evaluates all its arguments; it does not stop at the first TRUE. An error among them is the result."),
    (P, "operators", '=1+2&3+4', "Which goes first, + or &?", '"37"', ['10', '"1234"', '"327"'],
     "+ binds tighter than &, so both sums are done first and then joined: 3 & 7."),
    (P, "arrays", '=SUM({1,2,3}*{1;2;3})', "A row times a column, summed.", '36', ['14', '6', '#VALUE!'],
     "A row times a column is not an element-by-element product. It broadcasts to the full 3 by 3 multiplication table, "
     "which sums to 36; two rows, {1,2,3}*{1,2,3}, sum to 14."),
    (P, "lookup", '=MATCH(3,{1,2,4,5})', "3 is not in the list and there is no third argument.", '2', ['#N/A', '3', '4'],
     "Without a third argument MATCH does an approximate match on ascending data: the position of the largest value not above 3."),
    (P, "lookup", '=XLOOKUP(2,{1,2,2,3},{"a","b","c","d"},,0,-1)', "Two items match. Which one is returned?", '"c"', ['"b"', '"a"', '"d"'],
     "The last argument, -1, searches from the last item to the first, so the later of the two 2s wins. The default search returns \"b\"."),
    (P, "arrays", '=SUM({1,2,3}>1)', "How many of 1, 2, 3 are greater than 1, according to SUM?", '0', ['2', '5', '#VALUE!'],
     "The comparison makes an array of booleans, and SUM ignores booleans inside an array. "
     "Convert them first: =SUM(--({1,2,3}>1)) is 2."),
    (P, "let-lambda", '=LAMBDA(x,x+1)', "A LAMBDA on its own in a cell.", '#CALC!', ['#NAME?', '#VALUE!', '0'],
     "A LAMBDA is a function, not a value a cell can show. Until it is called, the result is #CALC!."),
    (P, "let-lambda", '=LAMBDA(a,[b],IF(ISOMITTED(b),"none",b))(1)', "The call gives only one argument.", '"none"', ['0', '#VALUE!', '""'],
     "Square brackets mark a LAMBDA parameter as optional. ISOMITTED tells whether the caller left it out."),
    (P, "let-lambda", '=SUM(SCAN(0,{1,2,3},LAMBDA(a,v,a+v)))', "What is the sum of what SCAN returns?", '10', ['6', '12', '3'],
     "SCAN returns every running total, here 1, 3 and 6. Their sum is 10."),
    (P, "precision", '=123456789012345678-123456789012345000', "Two 18-digit numbers that differ at the end.", '0', ['678', '672', '680'],
     "Excel keeps the first 15 significant digits of a typed number and makes the rest zeros. "
     "Both numbers are stored as 123456789012345000."),
    (P, "precision", '=ROUND(2.675,2)', "Python and JavaScript round this to 2.67.", '2.68', ['2.67', '2.7', '2.675'],
     "The binary64 number nearest 2.675 lies slightly below it, which is why other languages give 2.67. "
     "Excel gives 2.68, the result of rounding the decimal number as typed."),
    (P, "coercion", '=IF(TRUE,,"x")', "The second argument is empty.", '0', ['""', '"x"', 'FALSE'],
     "An argument left empty between commas is a blank value, and a formula whose result is blank shows 0."),
    (P, "operators", '=2^3^2', "In which order are two ^ applied?", '64', ['512', '36', '81'],
     "Excel works through a chain of ^ from left to right: (2^3)^2. Mathematics and most languages go right to left and give 2^9 = 512."),
    (P, "operators", '=1<2<3', "A chained comparison.", 'FALSE', ['TRUE', '#VALUE!', '1'],
     "There is no chained comparison. 1<2 gives TRUE, and TRUE<3 is FALSE because a boolean is greater than any number. "
     "For the same reason =3>2>1 is TRUE."),

    (E, "dates", '=DAY(0)', "What day of the month is serial number 0?", '0', ['1', '31', '#NUM!'],
     "Serial number 0 is treated as day 0 of January 1900, a date that never existed. YEAR(0) is 1900 and MONTH(0) is 1."),
    (E, "text-format", '=TEXT(5,"[>3]""big"";""small""")', "A format code with a condition in square brackets.", '"big"',
     ['"small"', '"5"', '#VALUE!'],
     "A section of a format code can start with its own condition in square brackets. "
     "5 meets [>3], so the first section's quoted text is used; 2 gives \"small\"."),
    (E, "numbers", '=POWER(-8,1/3)', "The cube root of a negative number.", '-2', ['#NUM!', '2', '#VALUE!'],
     "A negative number to a fractional power is usually #NUM!, as POWER(-8,0.5) is. "
     "For the exponent 1/3 Excel returns the real cube root; the stored value is -1.9999999999999998, which shows as -2."),
    (E, "numbers", '=ATAN2(1,0)', "Which argument is x?", '0', ['1.5707963267949', '0.785398163397448', '#DIV/0!'],
     "Excel's ATAN2 takes x first and y second, the reverse of most programming languages. "
     "The point x=1, y=0 lies on the x-axis, at angle 0; ATAN2(0,1) is 1.5707963267949."),
    (E, "arrays", '=COUNT({1,2;3,4}*{1,2,3})', "A 2 by 2 array times a row of three.", '4', ['6', '#N/A', '0'],
     "The two shapes do not fit, so the result is 2 rows by 3 columns with #N/A where one operand has no value. "
     "COUNT counts the four numbers and skips the two errors."),
    (E, "lookup", '=MATCH(3,{5,4,2,1})', "The list is in descending order and there is no third argument.", '#N/A', ['2', '3', '4'],
     "Without a third argument MATCH assumes the values ascend. These descend, so the search fails; with match type -1 the answer is 2."),
    (E, "lookup", '=VLOOKUP("a*",{"apple",1;"a*",2},2,FALSE)', "An exact match for the text a*.", '1', ['2', '#N/A', '#VALUE!'],
     "In an exact-match lookup of text, * and ? are wildcards, so \"a*\" matches \"apple\" first. "
     "To look for a real asterisk write \"a~*\", which returns 2."),
    (E, "lookup", '=LOOKUP(9.99E+307,{1,"x",3,"y"})', "A huge number looked up in a mixed list.", '3', ['"y"', '#N/A', '1'],
     "LOOKUP compares the number only with numbers, so the texts are skipped. A number larger than all of them lands on the last number."),
    (E, "lookup", '=LOOKUP(2,1/{1,0,1,0},{"a","b","c","d"})', "Looking for 2 in a list of 1s and errors.", '"c"', ['#DIV/0!', '"a"', '"d"'],
     "1/{1,0,1,0} is 1, #DIV/0!, 1, #DIV/0!. LOOKUP ignores the errors and, looking for 2 among 1s, settles on the last 1: "
     "a way to find the last item that meets a condition."),
    (E, "lookup", '=HLOOKUP(TRUE,{0,1;"no","yes"},2,FALSE)', "Does TRUE find the 1?", '#N/A', ['"yes"', '"no"', '#VALUE!'],
     "Lookups do not convert types. TRUE is not the number 1, so there is no match; looking up 1 returns \"yes\"."),
    (E, "arrays", '=SUMPRODUCT({TRUE,TRUE},{1,2})', "Booleans in a SUMPRODUCT.", '0', ['3', '2', '#VALUE!'],
     "SUMPRODUCT treats array entries that are not numbers as 0, booleans included: with {1,1} the answer is 3. "
     "That is why conditions are written with -- in front."),
    (E, "let-lambda", '=LAMBDA(a,b,a+b)(1)', "Two parameters, one argument.", '#VALUE!', ['1', '#N/A', '#CALC!'],
     "A LAMBDA must be given every parameter that is not marked optional; calling it with one missing is #VALUE!. "
     "An empty argument, as in (1,), counts as blank and gives 1."),
    (E, "let-lambda", '=LET(f,LAMBDA(self,n,IF(n<2,1,n*self(self,n-1))),f(f,5))', "A LAMBDA that is passed to itself.", '120',
     ['#NAME?', '#CALC!', '#NUM!'],
     "A LAMBDA defined in LET cannot call itself by its own name; that is #NAME?. "
     "It can receive itself as an argument, and passing f to f gives recursion: 5 factorial."),
    (E, "let-lambda", '=MAP({1,2},LAMBDA(x,{1,2}))', "Each call of the LAMBDA returns an array.", '#CALC!', ['{1,2;1,2}', '#VALUE!', '#SPILL!'],
     "Each call of the LAMBDA in MAP must return a single value. Excel has no arrays of arrays; a nested array is #CALC!."),
    (E, "let-lambda", '=TYPE(LAMBDA(x,x))', "What TYPE is a function?", '128', ['16', '64', '#CALC!'],
     "TYPE has a code for a function value: 128. An error is 16 and an array is 64."),
    (E, "precision", '=9.999999999999999=10', "The literal has sixteen digits.", 'FALSE', ['TRUE', '#NUM!', '#VALUE!'],
     "Excel keeps the first 15 digits of a typed number and drops the rest without rounding. "
     "The literal is stored as 9.99999999999999, which is not 10."),
    (E, "precision", '=2^53+1-2^53', "Add 1, then take the big number away again.", '0', ['1', '2', '#NUM!'],
     "Above 2^53 binary64 cannot hold every whole number. 2^53+1 rounds back to 2^53, so the 1 is lost before the subtraction."),
    (E, "precision", '=1E-308/1E+10', "A very small number divided by a large one.", '0', ['1E-318', '#NUM!', '#DIV/0!'],
     "The true quotient, 1E-318, is below the smallest normal binary64 number, about 2.2E-308. "
     "Excel does not return such subnormal numbers; the result is 0."),
    (E, "precision", '=INT((0.1+0.7)*10)', "C and JavaScript say 7.", '8', ['7', '7.999999999999999', '#NUM!'],
     "On its own, =(0.1+0.7)*10 is stored as 7.999999999999999, which other languages cut down to 7. "
     "Excel's INT and TRUNC both return 8 for it."),
    (E, "precision", '=2^53&""', "2^53 is 9007199254740992. What is it as text?", '"9007199254740990"',
     ['"9007199254740992"', '"9.00719925474099E+15"', '"9007199254740991"'],
     "The stored number is exactly 9007199254740992. Turning a number into text gives 15 significant digits, and the sixteenth becomes 0."),
    (E, "numbers", '=HEX2DEC("FFFFFFFFFF")', "Ten hex digits, all F.", '-1', ['1099511627775', '#NUM!', '255'],
     "HEX2DEC reads ten hex digits as a 40-bit two's-complement number, so the top bit is the sign. "
     "\"7FFFFFFFFF\" is the largest positive value, 549755813887."),
    (E, "coercion", '=ISTEXT(+"5")', "Does a unary plus turn text into a number?", 'TRUE', ['FALSE', '#VALUE!', '5'],
     "Unary plus does nothing at all, not even a conversion: +\"5\" is still text. Unary minus converts: -\"5\" is the number -5."),
    (E, "arrays", '=TEXTJOIN(",",,SORT({3,1,2}))', "SORT on a row of three numbers.", '"3,1,2"', ['"1,2,3"', '"3,2,1"', '#VALUE!'],
     "SORT sorts rows by default, and {3,1,2} is a single row, so nothing moves. As a column, {3;1;2}, it sorts to 1,2,3."),
    (E, "arrays", '=INDEX(TEXTSPLIT("a,b;c",",",";"),2,2)', "The second row of the split has one item. What is in its second column?", '#N/A',
     ['""', '"c"', '#REF!'],
     "TEXTSPLIT returns a rectangle. The second row has only one item, so the missing cell is filled with #N/A unless a pad value is given."),
    (E, "dates", '=YEAR(DATE(1899,12,31))', "The day before Excel's calendar starts.", '3799', ['1899', '#NUM!', '1900'],
     "DATE adds 1900 to a year below 1900, and 1899 is no exception. The result is 31 December 3799, serial number 693962."),
    (E, "text", '=ROMAN(499,4)', "ROMAN with form 4.", '"ID"', ['"CDXCIX"', '"XDIX"', '"VDIV"'],
     "ROMAN's second argument picks how concise the numeral is, from 0 (classic, CDXCIX) to 4 (simplified). "
     "Form 4 writes 499 as one before five hundred."),
    (E, "precision", '=PI()=3.14159265358979', "PI() against its first 15 digits.", 'TRUE', ['FALSE', '#VALUE!', '0'],
     "PI() is 3.141592653589793 and the literal stops two digits short, so the two binary64 numbers differ. "
     "Comparison operators compare numbers rounded to 15 significant digits, where they agree."),
    (E, "lookup", '=MATCH(2,{1,2,2,2,3},1)', "Three items equal the lookup value. Which position?", '4', ['2', '3', '5'],
     "An approximate match returns the last of several equal values, not the first. An exact match, with 0, returns 2."),
    (E, "coercion", '=AVERAGE(2,)', "The second argument is empty.", '1', ['2', '#VALUE!', '#DIV/0!'],
     "The empty second argument is not ignored: it counts as a zero. The average of 2 and 0 is 1."),
    (E, "dates", '=DATEDIF(DATE(2024,1,31),DATE(2024,3,1),"md")', "Days between 31 January and 1 March 2024, ignoring months and years.", '-1',
     ['1', '2', '30'],
     "The \"md\" unit of DATEDIF can give a negative count, as it does here; Microsoft's documentation warns against using it. "
     "The whole gap, with \"d\", is 30 days."),
]

# Formulas to try next in the Formula Explorer, by puzzle formula (fxi1 pick 13). The Explorer
# calculates them; they are never shown as Excel's answers, so Excel is not asked for them.
FOLLOW_UPS = {
    '="abc"="ABC"': ['=EXACT("abc","ABC")'],
    '=SUBSTITUTE("Banana","A","x")': ['=SUBSTITUTE("Banana","a","x")', '=SUBSTITUTE(UPPER("Banana"),"A","x")'],
    '=INT(-3.5)': ['=TRUNC(-3.5)', '=ROUNDDOWN(-3.5,0)'],
    '="10"<"9"': ['=VALUE("10")<VALUE("9")'],
    '=MATCH("b",{"a","B","c"},0)': ['=XMATCH("b",{"a","B","c"})'],
    '=FIND("s","Success")': ['=SEARCH("s","Success")'],
}

# Other Excel answers the explanations quote: (formula, shown).
SUPPORT = [
    ('=SUBSTITUTE("Banana","a","x")', '"Bxnxnx"'), ('=TRUNC(-3.5)', '-3'), ('=LEFT(12345,2)+1', '13'),
    ('=SEARCH("s","Success")', '1'), ('=TEXT(1234,"0E+00")', '"1E+03"'), ('="a">999', 'TRUE'), ('=FALSE>"z"', 'TRUE'),
    ('=SUM({1,2,3}*{1,2,3})', '14'), ('=XLOOKUP(2,{1,2,2,3},{"a","b","c","d"})', '"b"'), ('=SUM(--({1,2,3}>1))', '2'),
    ('=3>2>1', 'TRUE'), ('=YEAR(0)', '1900'), ('=MONTH(0)', '1'), ('=TEXT(2,"[>3]""big"";""small""")', '"small"'),
    ('=POWER(-8,0.5)', '#NUM!'), ('=ATAN2(0,1)', '1.5707963267949'), ('=ROWS({1,2;3,4}*{1,2,3})', '2'),
    ('=COLUMNS({1,2;3,4}*{1,2,3})', '3'), ('=MATCH(3,{5,4,2,1},-1)', '2'),
    ('=VLOOKUP("a~*",{"apple",1;"a*",2},2,FALSE)', '2'), ('=HLOOKUP(1,{0,1;"no","yes"},2,FALSE)', '"yes"'),
    ('=SUMPRODUCT({1,1},{1,2})', '3'), ('=LAMBDA(a,b,a+b)(1,)', '1'), ('=LET(f,LAMBDA(n,IF(n<2,1,n*f(n-1))),f(5))', '#NAME?'),
    ('=TYPE(1/0)', '16'), ('=TYPE({1,2})', '64'), ('=9.999999999999999', '9.99999999999999'), ('=1E-308/10', '0'),
    ('=TRUNC((0.1+0.7)*10)', '8'), ('=HEX2DEC("7FFFFFFFFF")', '549755813887'), ('=-"5"', '-5'),
    ('=TEXTJOIN(",",,SORT({3;1;2}))', '"1,2,3"'), ('=DATE(1899,12,31)', '693962'), ('=ROMAN(499)', '"CDXCIX"'),
    ('=MATCH(2,{1,2,2,2,3},0)', '2'), ('=DATEDIF(DATE(2024,1,31),DATE(2024,3,1),"d")', '30'), ('=1.1-1=0.1', 'TRUE'),
    ('=1+1E-14=1', 'FALSE'), ('=ISBLANK(IF(TRUE,,))', 'TRUE'), ('=10<9', 'FALSE'),
]


def general(x):
    """A number as Excel shows it with 15 significant digits (General, wide column)."""
    if x == 0:
        return "0"
    s = "%.15g" % x
    if "e" in s:
        mantissa, exponent = s.split("e")
        return "%sE%s%02d" % (mantissa, exponent[0], abs(int(exponent)))
    return s


def shown(value):
    kind = value["type"]
    if kind == "number":
        return general(struct.unpack(">d", bytes.fromhex(value["bits"]))[0])
    if kind == "text":
        return '"%s"' % value["value"]
    if kind == "boolean":
        return "TRUE" if value["value"] else "FALSE"
    if kind == "error":
        return value["code"]
    raise ValueError(kind)


def recorded(value):
    if value["type"] == "number":
        return {"type": "number", "value": struct.unpack(">d", bytes.fromhex(value["bits"]))[0], "bits": value["bits"]}
    if value["type"] == "error":
        return {"type": "error", "value": value["code"]}
    return {"type": value["type"], "value": value["value"]}


def ask(conn, formulas):
    """Excel's answer to each formula: (typed value, spill or None), through sheet cases of twelve probes."""
    sheets = [{"name": "S", "cells": {"A1": {"type": "number", "bits": "0000000000000000"}}}]
    rows = []
    for start in range(0, len(formulas), 12):
        probes = [{"at": "S!C%d" % (3 + 40 * i), "formula": f} for i, f in enumerate(formulas[start:start + 12])]
        rows.append([protocol.sheet_case(sheets, probes)])
    reply = conn.submit_rows(protocol.CASE_FUNCTION, rows, priority="interactive").result(timeout=600)
    answers = []
    for row in reply["rows"]:
        if row["type"] != "sheet_case":
            raise SystemExit("not a sheet case answer: %r" % (row,))
        answers.extend(row["probes"])
    if len(answers) != len(formulas):
        raise SystemExit("asked %d formulas, got %d answers" % (len(formulas), len(answers)))
    return reply, answers


def main():
    quiz = QUIZ.read_text(encoding="utf-8")
    problems = []
    formulas = [p[2] for p in PUZZLES]
    if len(set(formulas)) != len(formulas):
        problems.append("a formula occurs twice")
    for tier, topic, formula, question, say, wrong, why in PUZZLES:
        if "f: '%s'" % formula in quiz:
            problems.append("%s is already in what-does-excel-say.js" % formula)
        if len(set(wrong)) != 3 or say in wrong:
            problems.append("%s: needs three distinct wrong answers that are not the answer" % formula)
    conn = client.Connection.open(name="daily-puzzles")
    reply, answers = ask(conn, formulas + [f for f, _ in SUPPORT])
    conn.close()
    puzzles, counts, support = [], {}, []
    for (tier, topic, formula, question, say, wrong, why), answer in zip(PUZZLES, answers):
        if "value" not in answer or answer.get("spill"):
            problems.append("%s: Excel gave no single value: %r" % (formula, answer))
            continue
        if shown(answer["value"]) != say:
            problems.append("%s: authored %s, Excel says %s" % (formula, say, shown(answer["value"])))
        counts[tier] = counts.get(tier, 0) + 1
        puzzle = {"id": "%s-%02d" % (tier, counts[tier]), "tier": tier, "topic": topic, "formula": formula,
                  "question": question, "answer": say, "wrong": wrong, "excel": recorded(answer["value"]),
                  "explanation": why}
        if formula in FOLLOW_UPS:
            puzzle["follow_ups"] = FOLLOW_UPS[formula]
        puzzles.append(puzzle)
    for (formula, say), answer in zip(SUPPORT, answers[len(PUZZLES):]):
        if "value" not in answer or shown(answer["value"]) != say:
            problems.append("support %s: authored %s, Excel says %r" % (formula, say, answer))
            continue
        support.append({"formula": formula, "answer": say, "excel": recorded(answer["value"])})
    if counts != {N: 30, P: 30, E: 30}:
        problems.append("tier counts are %r, wanted 30 each" % counts)
    if problems:
        raise SystemExit("\n".join(problems))
    settings = reply["calculation_settings"]
    document = {
        "title": "What does Excel say? Daily puzzles",
        "bead": "dc-vyvpr",
        "generator": "docs/fun/tools/make_daily_puzzles.py",
        "captured": reply["timestamp"],
        "excel": {"version": reply["excel_version"], "build": reply["excel_build"], "file_version": reply["excel_file_version"],
                  "touchstone_env": reply["env_id"], "date1904": settings["Date1904"],
                  "decimal_separator": settings["DecimalSeparator"], "thousands_separator": settings["ThousandsSeparator"]},
        "conventions": {
            "formula": "English function names with comma argument separators; no cell references. Entered by Formula2 in a cell of an otherwise empty sheet.",
            "answer": "Excel's value as shown: a number with 15 significant digits, text in double quotes, TRUE or FALSE, or an error code. "
                      "wrong holds three wrong options in the same notation.",
            "excel": "What Excel returned: type (number, text, boolean, error), value, and for a number the 16 hex digits of its binary64 bits.",
            "excluded": "Formulas whose value depends on the date, the regional settings or the language of Excel, "
                        "and the ten formulas of what-does-excel-say.js.",
            "support": "Other formulas quoted in explanations, with Excel's answers from the same request.",
        },
        "tiers": [N, P, E],
        "puzzles": puzzles,
        "support": support,
    }
    OUT.write_text(json.dumps(document, indent=1, ensure_ascii=False) + "\n", encoding="utf-8", newline="\n")
    print("wrote %s: %d puzzles %r, %d support answers, Excel %s env %s" % (
        OUT, len(puzzles), counts, len(support), reply["excel_file_version"], reply["env_id"]))


main()
