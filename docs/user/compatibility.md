# Where DNA Calc differs from Excel

DNA Calc is made to give Excel's results, to the last digit, and to show your workbook as Excel does. In some places it can't, or it
depends on your computer. This page lists them and says what you can choose. Nothing you choose here changes your workbooks.

## All the choices in one place

**File**, **Options**, **Compatibility…** has them all:

- **Fonts:** Aptos or always Morrow Sans, and whether you want the card about a missing font.
- **Calculation:** whose processor's last digits you get, and which version of Excel DNA Calc answers as.

## The card with the amber (i)

A small amber (i) on the corner of a button or box marks such a place. Point at it, and a card says what differs and what you can do. With
the keyboard, go to the box and press F1. **Dismiss** closes the card, and **All settings…** opens **Compatibility…**. If you don't want to
see the card again, tick **Don't show this card again**. Under **Compatibility…** you can get it back.

So far only the font box has one.

## Fonts

New Excel workbooks use the font Aptos Narrow. It belongs to Microsoft and comes with Office, and we may not give it to you. So DNA Calc
uses the first of these that it finds:

1. Aptos, if it is installed on your computer.
2. The copy that Office keeps for itself, if you have Office on Windows.
3. Morrow Sans, an open font that comes with DNA Calc. Its letters look a little different but are as wide, so your text takes the
   same room as in Excel.

If you see Morrow Sans and would like Aptos, get it
[from Microsoft](https://www.microsoft.com/download/details.aspx?id=106087), for Windows or a Mac. Install it, then open DNA Calc again. In
Safari a web page sees only the fonts that came with the Mac, so there you keep Morrow Sans.

If you would rather see Morrow Sans everywhere, for example to have the same picture on all your computers, choose **Always use Morrow Sans in
its place**, on the card or under **Compatibility…**.

When another font is missing, DNA Calc takes one like it, and the letters and their widths can differ. The workbook keeps the name of its
font, so in Excel it looks as it always did.

## Functions

DNA Calc has all of Excel's worksheet functions except these. It refuses a formula with one of them and says why.

| Function | Why |
|---|---|
| COPILOT, TRANSLATE, DETECTLANGUAGE, STOCKHISTORY | A Microsoft service gives the answer |
| PY | The Python runs on Microsoft's computers |
| HAS, HASANY, HASALL, FLATTEN | They need lists in cells, which only a test version of Excel has so far |

CALL and REGISTER.ID can't be used in a cell in Excel either.

Some results depend on things that you can choose, under **File**, **Options**, **Compatibility…**, on the **Calculation** tab:

- **The processor.** Excel's last digit can differ between Intel and AMD computers.
- **The version of Excel.** Microsoft now and then changes what a function gives.

In a few rare cases Excel's answer depends on chance or on what it calculated before. DNA Calc then keeps to one steady answer or refuses
the formula. [Where Excel's answer can change](steady-answers.md) lists them, with examples. Our
[status page](https://dnacalc.com/status/) shows how results compare today.

## Regions

Your Windows region decides how dates and numbers are read and written, and DNA Calc follows it as Excel does. What is missing:

- **Japan:** the functions that count or convert double-byte characters, such as LENB and ASC, work only for plain Latin text. DNA Calc
  refuses the rest.
- **Turkey:** the letters i and ı are not yet treated as two different letters when text is compared or changed to capitals.
- **Thailand and Vietnam:** we have no data for these regions yet.

## Macros, add-ins and files

Macros and add-ins have pages of their own: [Macros in DNA Calc](macros.md) and [Add-ins in DNA Calc](add-ins.md).
