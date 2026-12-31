// result: 0
// An empty array that a `const` holds, whose uses agree on its type (PRF-388, D-1966),
// a copy after a write through an index signature (D-1969), and a generic view that is
// copied (D-1965): programs of the product's tests, with Node's result.
let failed = 0;
function check(id: number, actual: string, expected: string): void {
  if (actual !== expected) {
    console.log(`${id}: ${actual}`);
    if (failed === 0) {
      failed = id;
    }
  }
}
function n(p: number[]): string { p.push(1); return `n${p.length}`; }
function s(p: (number | string)[]): string { p.push("s"); return `s${p.length}`; }
function rn(p: readonly number[]): string { let t = 0; for (const x of p) { t += x; } return `r${t}`; }
function rs(p: readonly (number | string)[]): string { let t = ""; for (const x of p) { t += `${x}`; } return `t${t}`; }
function on(p: { readonly a: number[] }): string { p.a.push(2); return `o${p.a.length}`; }
function os(p: { readonly a: (number | string)[] }): string { p.a.push("u"); return `u${p.a.length}`; }
function orn(p: { readonly a: readonly number[] }): string { return rn(p.a); }
interface Nums { readonly a: number[] }
type Bag = { n: number };
function put(p: Record<string, string | number>): void { p.a = "s"; }
function putn(p: Record<string, number>): void { p.a = 3; }
function read(p: { readonly a: number }): string { return p.a.toFixed(1); }
function both(p: { readonly a: number | string }): string { return `${p.a}`; }
// An object's empty array that two functions write and read at one type.
function case1(): string {
  const o = { a: [] }; return on(o) + orn(o) + on(o) + rn(o.a);
}
// Its array given alone, and the object.
function case2(): string {
  const o = { a: [] }; return n(o.a) + rn(o.a) + on(o) + orn(o);
}
// Written at a union, and read at it.
function case3(): string {
  const o = { a: [] }; return os(o) + s(o.a) + rs(o.a);
}
// Read alone.
function case4(): string {
  const o = { a: [] }; return orn(o) + rs(o.a) + `${o.a.length}` + JSON.stringify(o);
}
// Two arrays, each of its own type.
function case5(): string {
  const o = { a: [], c: [] }; return n(o.a) + s(o.c) + rn(o.a) + rs(o.c);
}
// One deeper.
function case6(): string {
  const o = { b: { a: [] }, a: [] }; return on(o.b) + os(o) + rn(o.b.a) + rs(o.a);
}
// An element of a literal.
function case7(): string {
  const o = [[]]; return n(o[0]!) + rn(o[0]!);
}
// A place of a written type.
function case8(): string {
  const o = { a: [] }; const t = on(o); const q: Nums = o; return t + on(q) + orn(o);
}
// One that is assigned.
function case9(): string {
  const o = { a: [] }; const t = on(o); let q: number[] = [1]; q = o.a; return t + rn(q);
}
// One that is returned.
function case10(): string {
  const o = { a: [] }; const g = (): Nums => o; return on(g()) + orn(g());
}
// Another name of the array, and of the object.
function case11(): string {
  const o = { a: [] }; const v = o.a; const p = o; return n(v) + on(p) + rn(o.a);
}
// The names of patterns.
function case12(): string {
  const o = { b: { a: [] } }; const { b: p } = o; const { a } = p; return n(a) + on(p) + rn(o.b.a);
}
// A literal that holds it.
function case13(): string {
  const o = { a: [] }; const q = { x: o.a }; return n(q.x) + n(o.a) + rn(q.x);
}
// A copy of the object, which holds the array too.
function case14(): string {
  const o = { a: [] }; const p = { ...o }; return on(o) + on({ ...o }) + on(p) + rn(o.a);
}
// A copy of the array, which does not.
function case15(): string {
  const o = { a: [] }; const c = [...o.a]; return n(o.a) + n(c) + n(c) + rn(o.a);
}
// Copies of an array that nothing writes, each of its own type.
function case16(): string {
  const o = { a: [] }; const c = [...o.a]; const d = [...o.a]; return n(c) + n(c) + s(d) + s(d) + rn(c) + rs(d);
}
// One replaced in the copy.
function case17(): string {
  const o = { a: [] }; return os({ ...o, a: [1] }) + on(o) + on(o);
}
// Tested alone.
function case18(): string {
  const o = { a: [] }; let t = on(o); if (o.a && !!o) { t += n(o.a); } for (const k in o) { t += k; } return t + `${o.a ? 1 : 2}${typeof o.a}`;
}
// One on each way out of a condition.
function case19(): string {
  const b = Math.abs(-1) === 1; const o = b ? { a: [] } : { a: [] }; return on(o) + orn(o);
}
// A default of a pattern.
function case20(): string {
  const f = (o: { r?: string[] }): number => { const { r = [] } = o; r.push("a"); return r.length; }; return `${f({})}${f({ r: ["x"] })}`;
}
// A copy of an object that a call wrote through an index signature.
function case21(): string {
  const o = { a: 1 }; putn(o); return read({ ...o }) + read(o);
}
// The copy read at what the signature gives.
function case22(): string {
  const o = { a: 1 }; put(o); const c = { ...o }; return both({ ...o }) + both(c);
}
// The member replaced in the copy.
function case23(): string {
  const o = { a: 1 }; put(o); return read({ ...o, a: 2 });
}
// A generic function that gives a copy of a view back.
function case24(): string {
  const f = <T extends object>(x: Readonly<T>): T => { return { ...x }; }; const v: Bag = { n: 1 }; const c = f<Bag>(v); c.n = 5; return `${v.n}${c.n}`;
}
// The rest of a pattern, a copy too.
function case25(): string {
  const f = <T extends object>(x: Readonly<T>): T => { const { ...c } = x; return c; }; const v: Bag = { n: 1 }; const c = f<Bag>(v); c.n = 6; return `${v.n}${c.n}`;
}
// A view of the parameter, read.
function case26(): string {
  const f = <T, K extends keyof T>(x: Readonly<T>, k: K): T[K] => { return x[k]; }; const v: Bag = { n: 7 }; return `${f(v, "n")}`;
}
function main(): string {
  check(1, case1(), "o1r2o2r4");
  check(2, case2(), "n1r1o2r3");
  check(3, case3(), "u1s2tus");
  check(4, case4(), "r0t0{\"a\":[]}");
  check(5, case5(), "n1s1r1ts");
  check(6, case6(), "o1u1r2tu");
  check(7, case7(), "n1r1");
  check(8, case8(), "o1o2r4");
  check(9, case9(), "o1r2");
  check(10, case10(), "o1r2");
  check(11, case11(), "n1o2r3");
  check(12, case12(), "n1o2r3");
  check(13, case13(), "n1n2r2");
  check(14, case14(), "o1o2o3r6");
  check(15, case15(), "n1n1n2r1");
  check(16, case16(), "n1n2s1s2r2tss");
  check(17, case17(), "u2o1o2");
  check(18, case18(), "o1n2a1object");
  check(19, case19(), "o1r2");
  check(20, case20(), "12");
  check(21, case21(), "3.03.0");
  check(22, case22(), "ss");
  check(23, case23(), "2.0");
  check(24, case24(), "15");
  check(25, case25(), "16");
  check(26, case26(), "7");
  return String(failed);
}
