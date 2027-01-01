// result: 0
// The other forms that write or read an element of a union told apart by
// kind (INT-120, D-668): pattern and `for…of` targets, logical
// assignments, a key that may name a member, defaulted pattern keys, a
// match array beside a string or a record, intersections, a literal
// beside another literal, a byte array held at a record.
// (PRF-021, D-935) union-member-write: each write target is in the branch
// of its receiver's kind, after `instanceof Uint8Array` or
// `Array.isArray` (O-25 rejects a write through the union); the reads are
// still the union's.
function p(x: number[] | Uint8Array, i: number): number { if (x instanceof Uint8Array) { [x[i]] = [5]; } else { [x[i]] = [5]; } return x[i]; }
function o(x: string[] | { [k: number]: string }, i: number): string { if (Array.isArray(x)) { ({ a: x[i] } = { a: "z" }); } else { ({ a: x[i] } = { a: "z" }); } return x[i]; }
function fo(x: number[] | Uint8Array): number { if (x instanceof Uint8Array) { for (x[0] of [1, 2]) {} } else { for (x[0] of [1, 2]) {} } return x[0]; }
function l(x: number[] | Uint8Array, i: number): number { if (x instanceof Uint8Array) { x[i] ||= 7; x[i] ??= 8; } else { x[i] ||= 7; x[i] ??= 8; } return x[i]; }
function la(x: number[] | Uint8Array, i: number): number { if (x instanceof Uint8Array) { x[i] &&= 9; } else { x[i] &&= 9; } return x[i]; }
function k(x: number[] | Uint8Array, key: "length" | 0): number { return x[key]; }
function d(x: number[] | Uint8Array, i: number): number { const { [i]: c = 5 } = x; return c; }
function pk(x: number[] | Uint8Array, key: "length" | 0): number { const { [key]: c } = x; return c; }
function dn(w: string[] | Record<number, string>): string { const { "1": c = "d" } = w; return c; }
function s9(x: string | RegExpMatchArray, i: number): string { return x[i]; }
function c10(x: RegExpMatchArray | { [k: number]: string }, i: number): string { return x[i]; }
function ia(x: (Uint8Array & { e?: unknown }) | number[], i: number): number { return x[i]; }
function ib(x: (number[] & { e?: number }) | Uint8Array, i: number): number { return x[i]; }
function g<T extends number[]>(x: (T & { e?: number }) | string, i: number): number | string { return x[i]; }
function c13(c: boolean, t?: [number, string]): number | undefined { return (t || (c ? {} : { 0: 9 }))[0]; }
function gb(u: number[] | Record<number, number>, i: number): number { return u[i]; }
function c16(x: { [k: number]: string } | { [k: number]: string; n?: number }, i: number): string { return x[i]; }
function main(): number {
  const b = new Uint8Array([0, 0]);
  assert(p([1, 2], 1) === 5 && p(b, 1) === 5, "pattern target");
  assert(o(["a"], 0) === "z" && o({ 0: "q" }, 0) === "z", "object pattern target");
  let threw = false;
  // (PRF-020, D-933: O-22 rejects the implicit view; the cast keeps the run)
  try { o("str" as unknown as { [k: number]: string }, 0); } catch (e) { threw = e instanceof TypeError; }
  assert(threw, "string pattern target throws");
  assert(fo([0]) === 2 && fo(new Uint8Array([0])) === 2, "for-of target");
  assert(l([0], 0) === 7 && l(new Uint8Array([0]), 0) === 7, "||=");
  assert(la([1], 0) === 9 && la(new Uint8Array([0]), 0) === 0, "&&=");
  assert(k([4, 5], "length") === 2 && k(new Uint8Array([6]), 0) === 6 && k(new Uint8Array(3), "length") === 3, "key naming a member");
  assert(d([], 0) === 5 && d(new Uint8Array([3]), 0) === 3, "defaulted computed key");
  assert(pk([1, 2, 3], "length") === 3 && pk(new Uint8Array([8]), 0) === 8, "pattern key of names");
  assert(dn(["a"]) === "d" && dn(["a", "b"]) === "b" && dn({ 1: "r" }) === "r", "defaulted numeric name");
  const m = "xyz".match(/y/);
  if (m !== null) {
    assert(s9("ab", 1) === "b" && s9(m, 0) === "y", "string or match array");
    assert(c10(m, 0) === "y" && c10({ 0: "o" }, 0) === "o", "match array or record");
  }
  const ui = new Uint8Array([4]) as Uint8Array & { e?: unknown };
  assert(ia(ui, 0) === 4 && ia([5], 0) === 5, "bytes intersection");
  const ai = [6] as number[] & { e?: number };
  assert(ib(ai, 0) === 6 && ib(new Uint8Array([7]), 0) === 7, "array intersection");
  assert(g<number[]>([1, 2] as number[] & { e?: number }, 1) === 2 && g<number[]>("hi", 0) === "h", "generic intersection");
  assert(c13(true) === undefined && c13(false) === 9 && c13(true, [1, "s"]) === 1, "absent beside present literal");
  const r: Record<number, number>[] = [new Uint8Array([7])];
  assert(gb(r[0], 0) === 7 && gb([3], 0) === 3, "bytes held at a record");
  const recs: { [k: number]: string }[] = [["x"]];
  assert(c16(recs[0], 0) === "x", "one group read by name");
  return 0;
}
