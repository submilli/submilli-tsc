// result: 0
// console: undefined
// console: undefined
// console: undefined
// JSON.stringify of a value that has no JSON text, a function, a
// constructor and a value of a type parameter bounded by a function type,
// gives `undefined`. Upstream defect, row `json-stringify-undefined`: the
// back end stops the program at the first call (`cast failure`).
function one(): number {
  return 1;
}
function show<T extends () => number>(x: T): string {
  return JSON.stringify(x);
}
function main(): number {
  console.log(JSON.stringify(one));
  console.log(JSON.stringify(Number));
  console.log(show(one));
  return 0;
}
