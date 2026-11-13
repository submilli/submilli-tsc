// throws: MissingValueError: JSON.stringify: a function has no JSON text
// JSON.stringify of a value that has no JSON text, a function, a
// constructor and a value of a type parameter bounded by a function type:
// where JavaScript gives `undefined` at the type `string`, the run throws
// a named error, at the first call (O-126, D-198; the back end since
// `b13b1727`, SUB-2262).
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
