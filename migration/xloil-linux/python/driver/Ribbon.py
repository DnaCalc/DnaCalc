"""A tab on the ribbon, made by Python. Ribbon.xll beside this file loads it."""
import base64

import xloil as xlo

REGIONS = ["North", "South", "West"]
state = {"region": 0, "capitals": False, "count": 0}

# A picture can be a PIL image, the bytes of a file, or the name of one of the program's own.
DOT = base64.b64decode(
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==")

XML = """
<customUI xmlns="http://schemas.microsoft.com/office/2009/07/customui"><ribbon><tabs>
  <tab id="python" label="Python sales">
    <group id="report" label="Report">
      <button id="total" size="large" getLabel="total_label" getImage="total_picture" onAction="write_total"
              supertip="Writes the region and a number into the active cell."/>
      <dropDown id="region" label="Region" getItemCount="region_count" getItemLabel="region_label"
                getSelectedItemIndex="region_index" onAction="set_region"/>
      <toggleButton id="capitals" label="Capitals" getPressed="is_capitals" onAction="set_capitals"/>
      <editBox id="note" label="Note" onChange="write_note"/>
      <button id="later" label="In a moment" onAction="write_later"/>
    </group>
  </tab>
</tabs></ribbon></customUI>
"""


def _write(text):
    if state["capitals"]:
        text = text.upper()
    xlo.app().selection.value = text


def total_label(control):
    return f"Total ({state['count']})" if state["count"] else "Total"


def total_picture(control):
    return DOT


def write_total(control):
    state["count"] += 1
    _write(f"{REGIONS[state['region']]} {state['count']}")
    ribbon.invalidate(control.id)


def region_count(control):
    return len(REGIONS)


def region_label(control, index):
    return REGIONS[index]


def region_index(control):
    return state["region"]


def set_region(control, item, index):
    state["region"] = index


def is_capitals(control):
    return state["capitals"]


def set_capitals(control, pressed):
    state["capitals"] = pressed


def write_note(control, text):
    _write(f"note: {text}")


async def write_later(control):
    # This runs beside the program. excel_callback hands over what uses the workbook.
    xlo.excel_callback(lambda: _write("later"))


ribbon = xlo.ExcelGUI(ribbon=XML, funcmap=globals())
