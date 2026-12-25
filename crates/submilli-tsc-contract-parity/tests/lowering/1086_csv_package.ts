// result: [["a","b"],["1","2"]]
// The package `submilli:csv` (INT-160, #539): a row of text by each line.
import { parseRows } from "submilli:csv";
function main(): string { return JSON.stringify(parseRows("a,b\n1,2\n")); }
