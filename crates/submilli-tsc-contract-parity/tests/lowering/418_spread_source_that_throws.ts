// throws: TypeError
// A spread argument's value that throws stops the call before it is made
// (INT-044): `Object.hasOwn` of `null` throws JavaScript's `TypeError`
// while the arguments are evaluated, and the callee never runs.
let log = "";
function boom(): number[] {
  return Object.hasOwn(JSON.parse("null"), "a") ? [1] : [2];
}
function record(...xs: number[]): number {
  log += "called";
  return xs.length;
}
function main(): number {
  return record(1, ...boom());
}
