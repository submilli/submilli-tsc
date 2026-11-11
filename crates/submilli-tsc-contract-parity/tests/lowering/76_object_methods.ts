// result: 0
// console: [object console] [object Object]
// The methods every value has from the prelude's Object, called on values
// whose own interface declares none: an interface value, a host object
// and a constructor. (Of a function: script 89; Object.hasOwn of such
// values: script 90.)
import { stat, writeText } from "submilli:fs";
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function main(): number {
  writeText("o.txt", "x");
  const info = stat("o.txt");
  check(console.toString() === "[object console]", 1);
  check(info.toString() === "[object Object]", 2);
  check(Number.toString() === "function Number() { [native code] }", 3);
  check(console.toJson() === "{}", 4);
  console.log(console.toString(), info.toString());
  return failed;
}
