// result: 0
// A spread into a callee of no parameter, which TypeScript passes an
// empty tuple's spread (INT-044): the call passes nothing, and the spread's
// value is evaluated after the callee, from the call's
// `authored_arguments` (upstream's `emit_discarded_call_arguments`), of a
// function, a closure, a value of a function type and a method.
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
function none(): number {
  return 42;
}
function empty(): [] {
  log += "e";
  return [];
}
function callee(): () => number {
  log += "c";
  return () => 7;
}
function main(): number {
  log = "";
  check(none(...empty()) === 42 && log === "e", 1);
  log = "";
  const f = (): number => 7;
  check(f(...empty(), ...empty()) === 7 && log === "ee", 2);
  log = "";
  check(callee()(...empty()) === 7 && log === "ce", 3);
  log = "";
  const xs = [1, 2];
  check(xs.pop(...empty()) === 2 && log === "e", 4);
  check(none(...[]) === 42, 5);
  return failed;
}
