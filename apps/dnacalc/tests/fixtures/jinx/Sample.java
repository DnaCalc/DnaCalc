package dnacalc.sample;

import com.exceljava.jinx.*;
import com.exceljava.jinx.events.OnAfterCalculate;
import com.exceljava.jinx.events.OnSheetChange;
import com.exceljava.jinx.events.OnWorkbookBeforeSave;
import java.math.BigDecimal;
import java.time.LocalDate;
import java.time.LocalDateTime;
import java.time.LocalTime;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.atomic.AtomicInteger;

/** DNA Calc's own functions, macros and events for Jinx, the add-in for Java. `jinx_windows.rs` runs them. */
public class Sample {
    private static final AtomicInteger changes = new AtomicInteger();
    private static final AtomicInteger calculations = new AtomicInteger();
    private static final AtomicInteger volatileCalls = new AtomicInteger();
    private static final ConcurrentHashMap<String, Live> feeds = new ConcurrentHashMap<>();
    private static volatile boolean refuseSave = false;
    private final ExcelAddIn addIn;

    public Sample(ExcelAddIn addIn) {
        this.addIn = addIn;
    }

    // Numbers, text and logicals.
    @ExcelFunction(value = "jx.area", description = "The area of a rectangle.", category = "DNA Calc tests")
    @ExcelArguments({@ExcelArgument(value = "width", description = "The width"), @ExcelArgument(value = "height", description = "The height")})
    public static double area(double width, double height) {
        return width * height;
    }

    @ExcelFunction("jx.integer")
    public static int integer(int x) {
        return x;
    }

    @ExcelFunction("jx.long")
    public static long longer(long x) {
        return x;
    }

    @ExcelFunction("jx.byte")
    public static byte small(byte x) {
        return x;
    }

    @ExcelFunction("jx.float")
    public static float single(float x) {
        return x;
    }

    @ExcelFunction("jx.not")
    public static boolean not(boolean x) {
        return !x;
    }

    @ExcelFunction("jx.decimal")
    public static BigDecimal decimal(BigDecimal x) {
        return x.multiply(new BigDecimal("1.1"));
    }

    @ExcelFunction("jx.text")
    public static String text(String x) {
        return "[" + x + "]";
    }

    /** The Java type that a cell's value arrives as. */
    @ExcelFunction("jx.kind")
    public static String kind(Object x) {
        return x == null ? "null" : x.getClass().getSimpleName();
    }

    // Dates and times.
    @ExcelFunction("jx.day")
    public static String day(LocalDate x) {
        return x.toString();
    }

    @ExcelFunction("jx.moment")
    public static LocalDateTime moment(LocalDateTime x) {
        return x.plusHours(36);
    }

    @ExcelFunction("jx.time")
    public static String time(LocalTime x) {
        return x.toString();
    }

    // Arrays.
    @ExcelFunction(value = "jx.turned", autoResize = true)
    public static double[][] turned(double[][] rows) {
        double[][] turned = new double[rows[0].length][rows.length];
        for (int row = 0; row < rows.length; row++) {
            for (int column = 0; column < rows[0].length; column++) {
                turned[column][row] = rows[row][column];
            }
        }
        return turned;
    }

    @ExcelFunction(value = "jx.count_up", autoResize = true)
    public static int[] countUp(int n) {
        int[] numbers = new int[n];
        for (int i = 0; i < n; i++) {
            numbers[i] = i + 1;
        }
        return numbers;
    }

    @ExcelFunction(value = "jx.mixed", autoResize = true)
    public static Object[][] mixed() {
        return new Object[][] {{1.5, "a", true}, {null, "", -2}};
    }

    @ExcelFunction("jx.join")
    public static String join(String separator, String... parts) {
        return parts == null ? "none" : String.join(separator, parts);
    }

    // Errors.
    @ExcelFunction("jx.wrong")
    public static double wrong(String message) {
        throw new IllegalStateException(message);
    }

    @ExcelFunction("jx.returned_error")
    public static Object returnedError() {
        return new ArithmeticException("returned");
    }

    /** Java's runtime meets a memory fault here and turns it into an exception: no crash. */
    @ExcelFunction("jx.null_fault")
    public static int nullFault(int times) {
        int caught = 0;
        Sample[] nothing = new Sample[1];
        for (int i = 0; i < times; i++) {
            try {
                caught -= nothing[0].addIn.hashCode();
            } catch (NullPointerException expected) {
                caught++;
            }
        }
        return caught;
    }

    @ExcelFunction("jx.deep")
    public static String deep() {
        try {
            return String.valueOf(fall(1));
        } catch (StackOverflowError expected) {
            return "stack overflow caught";
        }
    }

    private static long fall(long n) {
        return fall(n + 1) + n;
    }

    // Kinds of function.
    @ExcelFunction(value = "jx.volatile", isVolatile = true)
    public static int isVolatile() {
        return volatileCalls.incrementAndGet();
    }

    @ExcelFunction(value = "jx.thread", isThreadSafe = true)
    public static double threadSafe(double x) throws InterruptedException {
        Thread.sleep(5);
        return x * 2;
    }

    @ExcelFunction(value = "jx.hidden", isHidden = true)
    public static String hidden() {
        return "hidden";
    }

    // Cell references. Reading a formula needs a macro-type function.
    @ExcelFunction(value = "jx.about", isMacroType = true)
    public static String about(ExcelReference cell) {
        ExcelReference.Range range = cell.getRange();
        return cell.getAddress() + "|" + cell.getSheetName() + "|" + cell.getFormula() + "|" + cell.getNote() + "|"
                + range.getFirstRow() + "," + range.getFirstColumn() + "," + range.getLastRow() + "," + range.getLastColumn();
    }

    @ExcelFunction(value = "jx.caller", isMacroType = true)
    public String caller() {
        return addIn.getCaller().getAddress();
    }

    @ExcelFunction(value = "jx.call", isMacroType = true)
    public static String call() {
        ExcelCall call = ExcelCall.current();
        return call.getType() + "|" + call.getName() + "|" + call.getCaller().getAddress();
    }

    // Java objects in cells.
    public static class Person {
        final String name;

        Person(String name) {
            this.name = name;
        }
    }

    @ExcelFunction("jx.person")
    public static Person person(String name) {
        return new Person(name);
    }

    @ExcelFunction("jx.name")
    public static String name(Person person) {
        return person.name;
    }

    @ExcelFunction(value = "jx.kept", isVolatile = true)
    public int kept() {
        return addIn.getCachedObjectsCount();
    }

    /** Lets go of an object that a macro was given, which Jinx would keep for some seconds. */
    @ExcelMacro("jx.release")
    public boolean release(String id) {
        return addIn.releaseTransientObject(id);
    }

    // Converters.
    public enum Side {
        LEFT, RIGHT
    }

    @ExcelArgumentConverter
    public static Side readSide(String text) {
        return Side.valueOf(text.toUpperCase());
    }

    @ExcelReturnConverter
    public static String writeSide(Side side) {
        return side.name().toLowerCase();
    }

    @ExcelFunction("jx.other_side")
    public static Side otherSide(Side side) {
        return side == Side.LEFT ? Side.RIGHT : Side.LEFT;
    }

    // Live data.
    public static class Live extends Rtd<Object> {
        final List<String> history = new ArrayList<>();
        final String name;

        Live(String name) {
            super("waiting");
            this.name = name;
        }

        @Override
        public void onConnected() {
            history.add("connected");
            Thread sender = new Thread(() -> {
                try {
                    Thread.sleep(200);
                    if (name.equals("bad")) {
                        notifyError(new IllegalStateException("no feed"));
                    } else {
                        notify("live " + name);
                    }
                } catch (InterruptedException ended) {
                    // The program is closing.
                }
            });
            sender.setDaemon(true);
            sender.start();
        }

        @Override
        public void onDisconnected() {
            history.add("disconnected");
        }
    }

    @ExcelFunction("jx.live")
    public static Rtd<Object> live(String name) {
        return feeds.computeIfAbsent(name, Live::new);
    }

    @ExcelFunction(value = "jx.live_history", isVolatile = true)
    public static String liveHistory(String name) {
        Live live = feeds.get(name);
        return live == null ? "none" : String.join(",", live.history);
    }

    // Macros. Those that use Excel's objects are in Objects.java.
    @ExcelMacro(value = "jx.shortcut", shortcut = "Ctrl+Shift+J")
    public static void shortcut() {
        changes.set(3000);
    }

    @ExcelMacro("jx.add")
    public static double add(double a, double b) {
        return a + b;
    }

    @ExcelMacro("jx.fail")
    public static void fail() {
        throw new IllegalStateException("macro failed");
    }

    @ExcelMacro("jx.refuse_save")
    public static void refuseSave(boolean refuse) {
        refuseSave = refuse;
    }

    @ExcelMenu(value = "Count changes", menu = "DNA Calc tests", subMenu = "Counts", shortcut = "Ctrl+Shift+K")
    public static void menu() {
        changes.set(1000);
    }

    // Work for after the calculation.
    private static volatile String scheduled = "not run";

    @ExcelFunction("jx.schedule")
    public String schedule() {
        addIn.schedule(() -> scheduled = ExcelCall.current().getType().toString());
        return "asked";
    }

    @ExcelMacro("jx.scheduled")
    public static String scheduled() {
        return scheduled;
    }

    // Events.
    @OnSheetChange
    public static void changed(IUnknown sheet, IUnknown cells) {
        changes.incrementAndGet();
    }

    @OnAfterCalculate
    public static void calculated() {
        calculations.incrementAndGet();
    }

    @OnWorkbookBeforeSave
    public static boolean beforeSave(IUnknown workbook, boolean saveAsUi, boolean cancel) {
        return refuseSave || cancel;
    }

    @ExcelMacro("jx.counts")
    public static String counts() {
        return changes.get() + "," + (calculations.get() > 0);
    }

    // The ribbon's button.
    @ExcelAction("jx.pressed")
    public static void pressed(IUnknown control) {
        changes.set(2000);
    }

    /** Which Java this is. */
    @ExcelFunction("jx.java")
    public static String java() {
        return System.getProperty("java.version") + "|" + System.getProperty("java.home");
    }
}
