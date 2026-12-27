// throws: MissingValueError: `s` is missing: `JSON.stringify(u)` on line 13 found no value
// console: before
// console: after
// JSON.stringify of an `unknown` value that holds a function, where
// JavaScript gives `undefined` at the type `string` TypeScript gives the
// call: the value is missing where it is read as a `string` (O-126, D-198: the
// call stays `string`; D-1057), here at `s.length`, where JavaScript throws
// too; the call itself throws nothing, as in JavaScript (row
// `json-stringify-result`).
function main(): number {
  const u: unknown = main;
  console.log("before");
  const s = JSON.stringify(u);
  console.log("after");
  return s.length;
}
