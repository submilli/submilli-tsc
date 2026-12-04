// result: 0
// A byte array held at a record of wider values (I-299) reads a number and
// stores the ToNumber of what is written, as JavaScript does; a key of
// several literal names absent from an object literal reads `undefined`
// (INT-120 review, round 1).
function put(x: Uint8Array | { [k: number]: string | number }, i: number): void { x[i] = "a"; }
function put7(x: Uint8Array | { [k: number]: string | number }, i: number): void { x[i] = "7"; }
function add(x: Uint8Array | { [k: number]: string | number }, i: number): string | number { return (x[i] += "1"); }
function un(x: Uint8Array | { [k: number]: unknown }, i: number, v: unknown): void { x[i] = v; }
function num(x: Uint8Array | { [k: number]: string | number }, i: number): number { return (x[i] = 300); }
function k(t: [number, string] | undefined, key: 0 | 1): number | string | undefined { return (t || {})[key]; }
function main(): number {
  const b = new Uint8Array([1, 2, 3]);
  put(b, 0);
  assert(b[0] === 0, "NaN stored as 0: " + b[0]);
  put7(b, 1);
  assert(b[1] === 7, "a numeric string stored as its number");
  const r: { [k: number]: string | number } = { 0: "x" };
  put(r, 0);
  assert(r[0] === "a", "a record keeps the string");
  b[2] = 4;
  assert(add(b, 2) === "41" && b[2] === 41, "compound: the value is the string, the byte its number");
  un(b, 0, true);
  assert(b[0] === 1, "true stored as 1");
  un(b, 0, null);
  assert(b[0] === 0, "null stored as 0");
  assert(num(b, 1) === 300 && b[1] === 44, "a number wraps");
  assert(k(undefined, 0) === undefined && k(undefined, 1) === undefined, "absent literal");
  assert(k([5, "s"], 0) === 5 && k([5, "s"], 1) === "s", "tuple");
  return 0;
}
