// What the JavaScript wrapper promises beyond the guide's examples: see cases.py, whose names it shares. `cargo xtask libraries`
// runs it with the packed module.
import assert from "node:assert/strict";
import { CellError, DnaCalcError, Engine, toDate, toSerial } from "dnacalc";

const refused = (work, words) => assert.throws(work, (why) => why instanceof DnaCalcError && why.message.includes(words) || assert.fail(why));

const cases = {
    activated_workbook_and_sheet_last(engine) {
        const first = engine.newWorkbook(), second = engine.newWorkbook(), excel = first.application;
        first.set("A1", "first"), second.set("A1", "second");
        excel.get("Workbooks").get("Item", 2).call("Activate");
        assert.equal(excel.get("Range", "A1").get("Value"), "second");
        assert.equal(first.application.get("Range", "A1").get("Value"), "first");
    },
    an_object_goes_to_every_workbook_of_its_engine(engine) {
        const first = engine.newWorkbook(), second = engine.newWorkbook(), excel = first.application;
        first.set("A1", 5);
        excel.get("Range", "A1").call("Copy", second.application.get("Range", "B2"));
        assert.equal(second.get("B2"), 5);
        first.close();
        assert.equal(excel.get("Workbooks").get("Count"), 1);
        assert.equal(excel.type, "Application");
        excel.close();
        refused(() => first.get("A1"), "the workbook is closed");
        const other = new Engine(), stranger = other.newWorkbook().application.get("Range", "A1");
        refused(() => second.application.call("Union", stranger, stranger), "released");
        other.close();
    },
    a_refused_close_leaves_the_workbook_open(engine) {
        const book = engine.newWorkbook(), said = [];
        engine.define("CLOSING", () => {
            for (const one of [book, engine])
                try {
                    one.close();
                } catch (why) {
                    said.push(why.message);
                }
            return 1;
        });
        book.set("A1", "=CLOSING()");
        assert.equal(book.get("A1"), 1);
        assert.equal(said.length, 2);
        assert.equal(book.set("A2", 7).get("A2"), 7);
        assert.equal(book.application.get("Range", "A2").get("Value"), 7);
    },
    rows_must_have_the_shape_of_the_cells(engine) {
        for (const cells of [engine.newWorkbook(), engine.formula("=SUM(A1:B3)")]) {
            refused(() => cells.set("A1:B3", [[1, 2, 3], [4, 5, 6]]), "3 rows of 2 cells");
            cells.set("A1:B3", [[1, 2], [3, 4], [5, 6]]).set("A1:B1", [1, 2]).set("A1:B3", new Float64Array(6));
        }
    },
    names_of_a_formula_keep_out_of_its_sheets(engine) {
        assert.equal(engine.formula("=fee+Names!A1", { fee: 5 }).set("Names!A1", 100).value, 105);
        refused(() => engine.formula("=Q1", { Q1: 5 }), "address");
        refused(() => engine.define("SUM", (x) => x), "Excel");
    },
    dates_before_march_1900_and_from_1904(engine) {
        const book = engine.newWorkbook(), dates = [new Date(1900, 0, 1), new Date(1900, 1, 28), new Date(1900, 2, 1)];
        assert.deepEqual(book.set("A1:A3", dates).get("A1:A3"), [[1], [59], [61]]);
        assert.deepEqual(dates.map(toSerial), [1, 59, 61]);
        assert.deepEqual([1, 59, 61, 46387.5].map((serial) => toSerial(toDate(serial))), [1, 59, 61, 46387.5]);
        const macs = new Engine({ date1904: true });
        assert.equal(macs.DAY(new Date(2026, 11, 31)), 31);
        macs.close();
    },
    an_element_left_out_is_an_empty_cell(engine) {
        const scores = [5, , 7]; // eslint-disable-line no-sparse-arrays
        assert.equal(engine.COUNTA(scores), 2);
        assert.equal(engine.COUNTA([[5], [undefined], [7]]), 2);
        assert.equal(engine.newWorkbook().set("A1:A3", scores).set("B1", "=COUNTA(A1:A3)").get("B1"), 2);
        assert.equal(engine.MATCH(250, [100, 200, 300], undefined), 2);
        assert.equal(engine.MATCH(250, [100, 200, 300], 0), CellError.NA);
    },
    anything_with_entries_and_a_length_is_an_array(engine) {
        const prices = { 0: 18.5, 1: 21.99, length: 2 };
        assert.equal(engine.SUM(prices), engine.SUM([18.5, 21.99]));
        const book = engine.newWorkbook().set("B1:B2", prices);
        assert.equal(book.get("B2"), 21.99);
        assert.equal(engine.SUM({ 0: [1, 2], 1: { 0: 3, 1: 4, length: 2 }, length: 2 }), 10);
    },
    a_spill_is_read_by_its_first_cell(engine) {
        const book = engine.newWorkbook().set("D1", "=SEQUENCE(2,2)");
        assert.deepEqual(book.get("D1#"), [[1, 2], [3, 4]]);
        assert.throws(() => book.get("A1#"), /fills no others/);
    },
};

for (const [name, run] of Object.entries(cases)) {
    const engine = new Engine();
    try {
        run(engine);
        engine.close();
    } catch (why) {
        console.error(name, why);
        process.exitCode = 1;
    }
}
if (!process.exitCode) console.log("ok");
