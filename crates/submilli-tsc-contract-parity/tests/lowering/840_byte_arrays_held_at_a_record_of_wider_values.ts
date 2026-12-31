// result: 0
// A byte array held at a record of wider values (I-299) reads a number and
// stores the ToNumber of what is written, as JavaScript does; a key of
// several literal names absent from an object literal reads `undefined`
// (INT-120 review, round 1).
// (PRF-021, D-935) union-member-write: each write is in the branch of its
// receiver's kind, after `instanceof Uint8Array` (O-25 rejects a write
// through the union, and O-22 the byte array's implicit view as the
// record); the byte array's branch writes the ToNumber of the value
// (`Number`), which a byte array stores, and a compound assignment's value
// is still the string.
// (PRF-134) `at` reads each element anew: past `assert(at(b, 0) === 0)` TypeScript
// holds the element `0`, and no call takes that back (TS2367).
function at(b: Uint8Array, i: number): number {
  return b[i];
}
function put(x: Uint8Array | { [k: number]: string | number }, i: number): void { if (x instanceof Uint8Array) { x[i] = Number("a"); } else { x[i] = "a"; } }
function put7(x: Uint8Array | { [k: number]: string | number }, i: number): void { if (x instanceof Uint8Array) { x[i] = Number("7"); } else { x[i] = "7"; } }
function add(x: Uint8Array | { [k: number]: string | number }, i: number): string | number {
  if (x instanceof Uint8Array) {
    const s = x[i] + "1";
    x[i] = Number(s);
    return s;
  }
  return (x[i] += "1");
}
// (`Number` takes no `null` in the runtime's prelude: its ToNumber, 0, is
// written for it.)
function un(x: Uint8Array | { [k: number]: unknown }, i: number, v: unknown): void {
  if (x instanceof Uint8Array) {
    x[i] = v === null ? 0 : Number(v as string | number | bigint | boolean | undefined);
  } else {
    x[i] = v;
  }
}
function num(x: Uint8Array | { [k: number]: string | number }, i: number): number { return x instanceof Uint8Array ? (x[i] = 300) : (x[i] = 300); }
// (PRF-021, D-935) generic-limits: the tuple or the object literal is held
// at an object type of the names before the key reads it (O-34 rejects a
// key of `0 | 1` of a value that may be a tuple).
function k(t: [number, string] | undefined, key: 0 | 1): number | string | undefined {
  const o: { readonly 0?: number; readonly 1?: string } = t || {};
  return o[key];
}
function main(): number {
  const b = new Uint8Array([1, 2, 3]);
  put(b, 0);
  assert(at(b, 0) === 0, "NaN stored as 0: " + b[0]);
  put7(b, 1);
  assert(at(b, 1) === 7, "a numeric string stored as its number");
  const r: { [k: number]: string | number } = { 0: "x" };
  put(r, 0);
  assert(r[0] === "a", "a record keeps the string");
  b[2] = 4;
  assert(add(b, 2) === "41" && at(b, 2) === 41, "compound: the value is the string, the byte its number");
  un(b, 0, true);
  assert(at(b, 0) === 1, "true stored as 1");
  un(b, 0, null);
  assert(at(b, 0) === 0, "null stored as 0");
  assert(num(b, 1) === 300 && at(b, 1) === 44, "a number wraps");
  assert(k(undefined, 0) === undefined && k(undefined, 1) === undefined, "absent literal");
  assert(k([5, "s"], 0) === 5 && k([5, "s"], 1) === "s", "tuple");
  return 0;
}
