// throws: MissingValueError: JSON.stringify: a function has no JSON text
// console: before
// JSON.stringify of an `unknown` value that holds a function, where
// JavaScript gives `undefined` at the type `string` TypeScript gives the
// call: the run throws a named error there (O-126, D-198: the call stays
// `string`), which the back end does since `b13b1727` (SUB-2262; row
// `json-stringify-undefined`).
function main(): number {
  const u: unknown = main;
  console.log("before");
  const s = JSON.stringify(u);
  console.log("after");
  return s.length;
}
