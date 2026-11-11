// throws: TypeError
// console: before
// console: after
// JSON.stringify of an `unknown` value that holds `undefined` (a `void`
// result) gives `undefined`, as for a value that holds a function (script
// 83). Upstream defect, row `json-stringify-undefined`: the back end
// stops the program at the call (`cast failure`).
function noop(): void {}
function main(): number {
  const u: unknown = noop();
  console.log("before");
  const s = JSON.stringify(u);
  console.log("after");
  return s.length;
}
