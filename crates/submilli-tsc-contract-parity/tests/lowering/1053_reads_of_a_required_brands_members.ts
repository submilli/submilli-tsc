// result: 0
// The members a brand states and its primitive has not are of the type
// `undefined`, which JavaScript reads there (row `brand-member`, O-135;
// PRF-027): by name, by a key, in a pattern, of a type parameter, beside
// objects that have the member, and by a discriminant.
let failed = 0;
function check(got: string, want: string, id: number): void {
  if (got !== want) {
    console.log(String(id).concat(": ", got));
    if (failed === 0) {
      failed = id;
    }
  }
}
type Id = string & { __brand: "id" };
interface I { a: number }
function byName(x: string & I): string { return String(x.a); }
function byKey(x: Id): string { return String(x["__brand"]); }
function byPattern(x: Id): string { const { __brand, length } = x; return String(__brand).concat(String(length)); }
function byParameter({ __brand }: Id): string { return String(__brand); }
function byTarget(x: Id): string { let b: "id" | undefined; ({ __brand: b } = x); return String(b); }
function beside(x: (string & I) | I): number { return x.a ?? 3; }
function byKeys(x: Id, key: "length" | "__brand"): string { return String(x[key]); }
function bound<T extends Id>(x: T): string { return String(x.__brand); }
function generic<T extends string>(x: T & { __brand: "id" }): string { return String(x.__brand); }
function either<T extends string | { q: number }>(x: T & I): string { return String(x.a); }
function indexed(x: string & { [k: string]: number }): string { return String(x.foo); }
function chained(x: Id | undefined): string { return String(x?.__brand); }
function ofBoolean(x: boolean & I): string { return String(x.a); }
function ofNumber(x: number & { 0: string }): string { return String(x[0]); }
function ofTemplate(x: `a${string}` & { t: 1 }): string { return String(x.t).concat(String(x.length)); }
enum E { A, B }
function ofEnum(x: E & { t: 1 }): string { return String(x.t); }
function twice(x: Id & { u: 1 }): string { return String(x.u).concat(String(x.__brand), x.toUpperCase()); }
type U = (string & { k: "a" }) | { k: "a"; n: number } | { k: "b"; m: number };
function discriminated(x: U): string {
  if (x.k === "a") {
    return "a".concat(String(x.n));
  }
  if (typeof x === "string") {
    return "s".concat(x);
  }
  return String(x.m);
}
function tested(x: Id): string { return x.__brand ? "t" : "f"; }
function compared(x: Id): string { return x.__brand === "id" ? "y" : "n"; }
function assigned(x: Id, b: boolean): string {
  let v: "id" | undefined = x.__brand;
  if (b) {
    v = "id";
  }
  return v ?? "none";
}
function iterated(xs: Id[]): string {
  let r = "";
  for (const { __brand, length } of xs) {
    r += String(__brand).concat(String(length));
  }
  return r.concat(String(xs.map(({ __brand }) => __brand).length));
}
type BrandOf = Id extends { __brand: infer B } ? B : never;
function ofTheType(x: BrandOf, y: Id["__brand"]): string { return x.concat(y); }
class Holder {
  id: Id;
  constructor(id: Id) { this.id = id; }
  brand(): string { return String(this.id.__brand); }
}
// A read past a test of the same member is held, and narrowed: it reads no
// place.
type Opt = string & { k?: "b" };
type A = { k: "a" };
type Req = string & { k: "b" };
function again(x: Req): string {
  let r = "";
  if (x.k) { r += String(x.k); } else { r += "e".concat(String(x.k)); }
  if (x.k !== undefined) { r += String(x.k); }
  while (x.k !== undefined) { r += String(x.k); }
  if (typeof x.k === "string") { r += String(x.k); }
  if (x["k"] === undefined) { r += String(x["k"]); }
  if (!x["k"]) { r += String(x["k"]); }
  const s = x["k"] ?? x["k"];
  const t = x["k"] ? x["k"] : 1;
  return r.concat(String(s), String(t));
}
function againOf(x: A | Req, y: A | Opt): string {
  let r = "";
  if (x.k === undefined) { r += String(x["k"]).concat(String(x.k)); } else { r += x.k; }
  if (y.k === undefined) { r += String(y["k"]).concat(String(y.k)); } else { r += y.k; }
  return r;
}
function againDeep(p: { r?: Req }): string {
  if (p.r?.k !== undefined) { return String(p.r.k); }
  return "none";
}
// By a key of one literal type, and of a member of a phantom one.
type Deep = string & { o?: { p?: number; q?: { r: string }[] } };
function byParameterKey(x: Req, k: "k"): string {
  if (x[k] === undefined) { return String(x[k]).concat(String(x[k] ?? "d")); }
  return "v";
}
function byOptionalKey(x: Opt, k: "k"): string {
  if (x[k] !== "b") { return String(x[k]); }
  return "v";
}
function byOtherKeys(x: Req, y: Opt): string {
  let r = "";
  for (const k of ["k"] as "k"[]) {
    if (x[k] === undefined && y[k] === undefined) { r += String(x[k]).concat(String(y[k])); }
  }
  let one: "k" = "k";
  if (x[one] === undefined) { r += String(x[one]); }
  return r;
}
function deep(x: Deep, w: { x?: Deep }): string {
  let r = "";
  if (x.o?.p === undefined) { r += String(x.o?.p); }
  if (x.o !== undefined && x.o.p !== undefined) { r += String(x.o.p); }
  if (x.o?.q && x.o.q[0].r === "s") { r += x.o.q[0].r; }
  if (w.x?.o?.p === undefined) { r += String(w.x?.o?.p); }
  if ((x.o)?.p === undefined) { r += String((x.o)?.p); }
  return r;
}
let reads = 0;
function make(): Id { reads += 1; return "z" as Id; }
function main(): number {
  const id = "xy" as Id;
  const i = "xy" as string & I;
  check(byName(i), "undefined", 1);
  check(byKey(id), "undefined", 2);
  check(byPattern(id), "undefined2", 3);
  check(byParameter(id), "undefined", 4);
  check(byTarget(id), "undefined", 5);
  check(String(beside(i)).concat(String(beside({ a: 1 }))), "31", 6);
  check(byKeys(id, "length").concat(byKeys(id, "__brand")), "2undefined", 7);
  check(bound(id), "undefined", 8);
  check(generic(id), "undefined", 9);
  check(either(i), "undefined", 10);
  check(indexed("q" as string & { [k: string]: number }), "undefined", 11);
  check(chained(id).concat(chained(undefined)), "undefinedundefined", 12);
  check(ofBoolean(true as boolean & I), "undefined", 13);
  check(ofNumber(5 as number & { 0: string }), "undefined", 14);
  check(ofTemplate("ab" as `a${string}` & { t: 1 }), "undefined2", 15);
  check(ofEnum(E.B as E & { t: 1 }), "undefined", 16);
  check(twice("a" as Id & { u: 1 }), "undefinedundefinedA", 17);
  check(discriminated("z" as string & { k: "a" }), "sz", 18);
  check(discriminated({ k: "a", n: 5 }).concat(discriminated({ k: "b", m: 4 })), "a54", 19);
  check(tested(id).concat(compared(id)), "fn", 20);
  check(assigned(id, false).concat(assigned(id, true)), "noneid", 21);
  check(iterated([id, id]), "undefined2undefined22", 22);
  check(ofTheType("id", "id"), "idid", 23);
  check(new Holder(id).brand(), "undefined", 24);
  const v = make().__brand;
  check(String(v).concat(String(reads)), "undefined1", 25);
  const q = "q" as Req;
  check(again(q), "eundefinedundefinedundefinedundefined1", 26);
  check(againOf(q, "o" as Opt), "undefinedundefinedundefinedundefined", 27);
  check(againOf({ k: "a" }, { k: "a" }), "aa", 28);
  check(againDeep({ r: q }).concat(againDeep({})), "nonenone", 29);
  check(byParameterKey(q, "k").concat(byOptionalKey("o" as Opt, "k")), "undefineddundefined", 30);
  check(byOtherKeys(q, "o" as Opt), "undefinedundefinedundefined", 31);
  check(deep("d" as Deep, { x: "e" as Deep }), "undefinedundefinedundefined", 32);
  check(deep("d" as Deep, {}), "undefinedundefinedundefined", 33);
  return failed;
}
