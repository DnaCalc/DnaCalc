import com.healthmarketscience.jackcess.*;
import java.io.File;
import java.math.BigDecimal;
import java.time.*;
import java.util.*;

/** Writes Prices.accdb: made-up daily prices of twelve made-up funds, 2021 to 2025, with days missing. Same file content each time. */
public class MakeSample {
    public static void main(String[] a) throws Exception {
        File f = new File(a[0]); f.delete();
        String[] names = {"Alder Income","Birch Growth","Cedar Bond","Elm Balanced","Fir Small Companies","Hazel Property",
            "Juniper Global","Larch Money Market","Maple Dividend","Oak Large Companies","Pine Infrastructure","Willow Inflation"};
        Random r = new Random(20251225);
        try (Database db = DatabaseBuilder.create(Database.FileFormat.V2010, f)) {
            Table funds = new TableBuilder("Funds")
                .addColumn(new ColumnBuilder("Code", DataType.TEXT).setLengthInUnits(10))
                .addColumn(new ColumnBuilder("Name", DataType.TEXT).setLengthInUnits(60))
                .addColumn(new ColumnBuilder("Started", DataType.SHORT_DATE_TIME))
                .addIndex(new IndexBuilder(IndexBuilder.PRIMARY_KEY_NAME).addColumns("Code").setPrimaryKey()).toTable(db);
            Table prices = new TableBuilder("Prices")
                .addColumn(new ColumnBuilder("Code", DataType.TEXT).setLengthInUnits(10))
                .addColumn(new ColumnBuilder("Day", DataType.SHORT_DATE_TIME))
                .addColumn(new ColumnBuilder("Price", DataType.DOUBLE))
                .addColumn(new ColumnBuilder("Units", DataType.LONG))
                .addIndex(new IndexBuilder(IndexBuilder.PRIMARY_KEY_NAME).addColumns("Code", "Day").setPrimaryKey()).toTable(db);
            List<Object[]> rows = new ArrayList<>();
            for (int i = 0; i < names.length; i++) {
                String code = names[i].substring(0, names[i].indexOf(' ')).toUpperCase();
                LocalDate start = LocalDate.of(2021, 1, 4).plusDays(i % 4 == 3 ? 400 : 0);
                funds.addRow(code, names[i], start.atStartOfDay());
                double p = 50 + 15 * i, missing = i % 3 == 0 ? 0.03 : i % 3 == 1 ? 0.25 : 0.8; // daily, patchy, about weekly
                for (LocalDate d = start; d.getYear() < 2026; d = d.plusDays(1)) {
                    if (d.getDayOfWeek().getValue() > 5) continue;
                    p *= 1 + 0.0002 + 0.008 * r.nextGaussian();
                    boolean skip = r.nextDouble() < missing;
                    int units = 100 * (1 + r.nextInt(500));
                    if (skip && !d.equals(start)) continue;
                    rows.add(new Object[]{code, d.atStartOfDay(), Math.round(p * 100) / 100.0, units});
                }
            }
            prices.addRows(rows);
            System.out.println(rows.size() + " rows");
        }
    }
}
