// throws: MissingValueError: JSON.stringify: `undefined` has no JSON text
// console: before
// JSON.stringify of an `unknown` value that holds `undefined` (a `void`
// result): the run throws a named error there, as for a value that holds
// a function (script 83, O-126).
function noop(): void {}
function main(): number {
  const u: unknown = noop();
  console.log("before");
  const s = JSON.stringify(u);
  console.log("after");
  return s.length;
}
