import {Engine} from "dnacalc";
const e=new Engine();
const sales=[[10,20,30],[2,3,4]];
console.log(e.ROWS(sales),e.COLUMNS(sales));
const b=e.newWorkbook();
b.set("A1:B3",sales).set("D1","=SUMPRODUCT(A1:A3,B1:B3)");
console.log(b.get("A1:B3"),b.get("D1"));
const c=e.openWorkbook(b.save(),"sales.xlsx");
console.log(c.get("A1:B3"),c.get("D1"));
c.set("A1:B3",[[10,2],[20,3],[30,4]]);
console.log(c.get("D1"));
e.close()
