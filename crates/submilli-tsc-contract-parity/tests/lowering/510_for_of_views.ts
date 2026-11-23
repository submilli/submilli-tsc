// result: 0
// `for…of` over values the lowering views (INT-022, D-360): an
// intersection as its one part that is no object type (an array, a
// read-only array), a type parameter's value through its bound and then as
// the bound's part, a `T[K]` and a conditional type's value through their
// bounds, a branded string as its primitive; a head outside the loop of
// such values, and of values of its own type that hold generic functions
// (no conversion is made, none is needed).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function id<T>(x: T): T {
  return x;
}
function sumTagged<T extends number[] & { tag?: "x" }>(xs: T): number {
  let s = 0;
  for (const x of xs) s += x;
  return s;
}
function sumAt<T extends { a: number[] }, K extends "a">(t: T, k: K): number {
  let s = 0;
  for (const x of t[k]) s += x;
  return s;
}
function sumIf<T>(xs: T extends 1 ? number[] : number[]): number {
  let s = 0;
  for (const x of xs) s += x;
  return s;
}
function isBranded(x: string): x is string & { __brand: 1 } {
  return x.length > 0;
}
function main(): number {
  const tagged: number[] & { tag?: "x" } = [1, 2];
  let out = "";
  for (const x of tagged) out += x;
  check(out === "12", 1);
  const ro: ReadonlyArray<number> & { tag?: "x" } = [3, 4];
  out = "";
  for (const x of ro) out += x;
  check(out === "34", 2);
  let y = 0;
  out = "";
  for (y of tagged) out += y;
  check(out === "12" && y === 2, 3);
  check(sumTagged([5, 6]) === 11, 4);
  check(sumAt({ a: [7, 8] }, "a") === 15, 5);
  check(sumIf<1>([9]) === 9, 6);
  const s: string = "ab";
  out = "";
  if (isBranded(s)) {
    for (const c of s) out += c + ".";
  }
  check(out === "a.b.", 7);
  let bytes = new Uint8Array(0);
  for (bytes of [new Uint8Array([1, 2])]) {}
  check(bytes.length === 2, 8);
  let f = id;
  let total = 0;
  for (f of [id, id]) total += f(3);
  check(total === 6, 9);
  return failed;
}
