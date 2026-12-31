import { XLOOKUP } from "dnacalc/functions";
const ids = [9007199254740992n, 9007199254740993n];
for (const keys of [ids, ids.map(String)]) {
    try {
        console.log(XLOOKUP(keys[1], keys, [125, 375]));
    } catch (error) {
        console.log(error.message);
    }
}
