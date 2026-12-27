// result: 0
// A spread argument that ends before an optional parameter of a built-in
// that tells no argument from `undefined` (INT-155, D-1109; the
// declaration's `OmittedNumber` and `OmittedString`: `Date.UTC`,
// `Array#lastIndexOf`, `splice` and `toSpliced`, `Number`, `String`):
// JavaScript passes nothing there, so the parameter has its default, and
// an `undefined` element is an argument.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
let log = "";
function none(): [] {
  log += "n";
  return [];
}
function made(year: number): [number, number?] {
  log += "m";
  return [year];
}
function at(...fields: [number, number?]): number {
  return Date.UTC(...fields);
}
function parsed(text: string): number {
  const [year, ...rest] = text.split("-").map(Number);
  return Date.UTC(year, ...rest);
}
function main(): number {
  const start = Date.UTC(2026);
  const day: [number, number, number] = [2026, 1, 2];
  check(Date.UTC(...day) === 1769990400000, 1);
  const short: [number, number?] = [2026];
  const long: [number, number?] = [2026, 1];
  const present: [number, number?] = [2026, undefined];
  check(Date.UTC(...short) === start && Date.UTC(...long) === 1769904000000, 2);
  check(Number.isNaN(Date.UTC(...present)), 3);
  const empty: number[] = [];
  const two: number[] = [1, 2];
  check(Date.UTC(2026, ...empty) === start && Date.UTC(2026, ...two) === 1769990400000, 4);
  check(at(2026) === start && at(2026, 1) === 1769904000000, 5);
  check(parsed("2026") === start && parsed("2026-1-2") === 1769990400000, 6);
  check(Date.UTC(2026, ...new Set([1, 2])) === 1769990400000, 7);
  const xs = [1, 2, 1, 3];
  const one: [number] = [1];
  const from: [number, number?] = [1, 1];
  const missing: [number, number?] = [1, undefined];
  check(xs.lastIndexOf(...one) === 2 && xs.lastIndexOf(...from) === 0 && xs.lastIndexOf(...missing) === 0, 8);
  check(xs.slice().splice(...one).join() === "2,1,3" && xs.slice().splice(...missing).join() === "", 9);
  check(xs.toSpliced(...one).join() === "1" && xs.toSpliced(...from).join() === "1,1,3", 10);
  check(String(...none()) === "" && Number(...none()) === 0 && log === "nn", 11);
  log = "";
  check(Date.UTC(...made(2026)) === start && log === "m", 12);
  check(Date.UTC(...[Date.UTC(...[1970]) + 1970]) === 0, 13);
  // A tuple that grew or shrank through a view of it as an array: its
  // length at run time decides.
  const grown: [number] = [1];
  const view: number[] = grown;
  view.push(0);
  check(xs.lastIndexOf(...grown) === 0 && xs.toSpliced(...grown).join() === "1,2,1,3", 14);
  const shrunk: [string] = ["1"];
  const texts: string[] = shrunk;
  texts.pop();
  check(Number(...shrunk) === 0 && String(...shrunk) === "", 15);
  check(Date!.UTC(...day) === 1769990400000 && (Date satisfies object).UTC(2026) === start, 16);
  return failed;
}
