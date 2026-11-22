// result: 0
// console: one
// console: two
// Methods of an interface of static dispatch read as values (INT-052):
// `console.log`, `Number.isInteger`, `Object.keys`, `Array.isArray` and
// `Temporal.PlainDate.compare` are the built-ins JavaScript reads, which
// read no receiver: the same value at every read, called with none,
// passed and held; `Number.parseFloat` is the global `parseFloat`. A
// literal key names the method as its property access does. Off another
// value of such an interface, which may be an object of its own, the
// read is only tested, after the receiver.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
// (A function of a rest parameter at a type of as many fixed ones is
// I-228's upstream defect: `once` takes a rest parameter too.)
function once(f: (...values: unknown[]) => void): void {
  f("two");
}
let reads = 0;
function theConsole(): Console {
  reads = reads + 1;
  return console;
}
function main(): number {
  const log = console.log;
  log("one");
  check(log === console.log, 1);
  once(console.log);
  check(typeof theConsole().log === "function", 2);
  check(reads === 1, 9);
  check([1, 1.5].map(Number.isInteger).join(",") === "true,false", 3);
  const keys = Object.keys;
  check(keys({ a: 1, b: 2 }).join(",") === "a,b", 4);
  const isArray = Array.isArray;
  check(isArray([1]) && !isArray("x"), 5);
  const dates = [Temporal.PlainDate.from("2021-01-01"), Temporal.PlainDate.from("2020-01-01")];
  dates.sort(Temporal.PlainDate.compare);
  check(dates[0].toString() === "2020-01-01", 6);
  const isFiniteNumber = Number["isFinite"];
  check(isFiniteNumber(1) && !isFiniteNumber(Infinity), 7);
  check(typeof console["log"] === "function", 8);
  check(Number.parseFloat === parseFloat && Number.parseInt === parseInt, 10);
  check(Number.parseFloat("2.5") === 2.5, 11);
  return failed;
}
