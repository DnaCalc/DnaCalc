package dnacalc.sample;

import com.exceljava.com4j.JinxBridge;
import com.exceljava.com4j.excel.Range;
import com.exceljava.com4j.excel._Application;
import com.exceljava.com4j.excel._Workbook;
import com.exceljava.com4j.excel._Worksheet;
import com.exceljava.jinx.ExcelAddIn;
import com.exceljava.jinx.ExcelFunction;
import com.exceljava.jinx.ExcelMacro;
import com.exceljava.jinx.events.OnSheetChange;
import com4j.COM4J;
import com4j.Com4jObject;
import com4j.util.ComObjectCollector;
import java.util.ArrayList;
import java.util.List;

/** Excel's objects from Java, through the open-source library jinx-com4j. `jinx_windows.rs` runs these. */
public class Objects {
    private static final List<String> changed = new ArrayList<>();
    private final ExcelAddIn addIn;

    public Objects(ExcelAddIn addIn) {
        this.addIn = addIn;
    }

    private interface Work {
        void run(_Application excel);
    }

    /** Java would let go of these objects at a time of its own choosing, so they are released here. */
    private void with(Work work) {
        ComObjectCollector made = new ComObjectCollector();
        COM4J.addListener(made);
        try {
            work.run(JinxBridge.getApplication(addIn));
        } finally {
            made.disposeAll();
            COM4J.removeListener(made);
        }
    }

    @ExcelMacro("jo.fill")
    public void fill() {
        with(excel -> {
            excel.getRange("H1:I2").setValue(new Object[][] {{1.0, "a"}, {2.5, true}});
            excel.getRange("H3").setFormula("=SUM(H1:H2)");
            excel.getRange("H4").setValue(String.valueOf(excel.getRange("H3").getValue()));
            excel.getRange("H1").getInterior().setColor(0x643720);
            excel.getRange("H1").getFont().setBold(true);
        });
    }

    /** Arrays of texts and numbers, which com4j passes as arrays of that type, not of any value. */
    @ExcelMacro("jo.plain")
    public void plain() {
        with(excel -> {
            excel.getRange("K1:L1").setValue(new String[] {"Ticker", "Price"});
            excel.getRange("K2:L2").setValue(new double[] {1.5, 2.5});
            excel.getRange("K3:L3").setValue(new int[] {3, 4});
        });
    }

    /** Runs a macro of an open workbook. */
    @ExcelMacro("jo.twice")
    public String twice(double number) {
        String[] answer = new String[1];
        with(excel -> answer[0] = String.valueOf(excel.run("Twice", number)));
        return answer[0];
    }

    @ExcelMacro("jo.look")
    public void look() {
        with(excel -> {
            _Workbook book = excel.getActiveWorkbook();
            _Worksheet sheet = book.getActiveSheet().queryInterface(_Worksheet.class);
            Range cells = sheet.getRange("H1:I2");
            Range last = ((Com4jObject) cells.getItem(2, 2)).queryInterface(Range.class);
            excel.getRange("H5").setValue(cells.getRows().getCount() + "," + last.getValue() + "," + last.is(_Worksheet.class) + ","
                    + excel.getRange("H1").getInterior().getColor() + "," + excel.getRange("H1").getFont().getBold());
            excel.getRange("H6").setValue(String.join(",", changed));
        });
    }

    /** Lets Java collect 2,000 of Excel's objects that nobody released. */
    @ExcelMacro("jo.litter")
    public void litter() {
        _Application excel = JinxBridge.getApplication(addIn);
        for (int i = 1; i <= 2000; i++) {
            excel.getRange("A" + i).getRow();
            if (i % 500 == 0) {
                System.gc();
            }
        }
        excel.getRange("H7").setValue("done");
    }

    @ExcelFunction("jo.later")
    public String later(String address, double value) {
        addIn.schedule(() -> with(excel -> excel.getRange(address).setValue(value)));
        return "asked";
    }

    @OnSheetChange
    public static void changed(Com4jObject sheet, Range cells) {
        changed.add(cells.getAddress());
    }
}
