// throws: TypeError
// console: before
// console: after
// JSON.stringify of an `unknown` value that holds a function gives
// `undefined`, at the type `string` TypeScript gives the call (row
// `json-stringify-result`): the run goes on, and the read of a member of
// `undefined` throws TypeError. Upstream defect, row
// `json-stringify-undefined`: the back end stops the program at the call
// (`cast failure`).
function main(): number {
  const u: unknown = main;
  console.log("before");
  const s = JSON.stringify(u);
  console.log("after");
  return s.length;
}
