// throws: MissingValueError: `s` is missing: `JSON.stringify(u)` on line 11 found no value
// console: before
// console: after
// JSON.stringify of an `unknown` value that holds `undefined` (a `void`
// result): the value is missing where it is read as a `string`, as for a
// value that holds a function (script 83, O-126, D-1057).
function noop(): void {}
function main(): number {
  const u: unknown = noop();
  console.log("before");
  const s = JSON.stringify(u);
  console.log("after");
  return s.length;
}
