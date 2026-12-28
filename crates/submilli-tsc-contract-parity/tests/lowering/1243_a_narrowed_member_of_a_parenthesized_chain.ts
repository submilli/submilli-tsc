// result: 0
// A member of a parenthesized `?.` chain (`(vs[i]?.t).v`) that TypeScript
// narrows, by a test or by a write, where the `?.` tests a read that may find
// no value (row `missing-value`, INT-143): each read of the member is a chain
// of its own, held, and has the narrowed type. Of a type parameter's type and
// of the type written out.
let failures = 0;
function check(ok: boolean, what: string): void {
  if (!ok) {
    console.log(what);
    failures++;
  }
}
type P = { v: number | null; at?: (n: number) => number; w: { u?: string } };
type H<T> = { t: T };
function tested<T extends P>(vs: H<T>[], i: number): number {
  return (vs[i]?.t).v !== null ? (vs[i]?.t).v + 1 : 0;
}
function element<T extends P>(vs: T[][], i: number): number {
  return (vs[i]?.[0]).at ? (vs[i]?.[0]).at(3) : 0;
}
function deep<T extends P>(vs: { h: H<T> }[], i: number): string {
  if ((vs[i]?.h.t).w.u !== undefined) {
    return (vs[i]?.h.t).w.u.toUpperCase();
  }
  return "none";
}
function asserted<T extends P>(vs: H<T>[], i: number): number {
  return (vs[i]?.t)!.v !== null ? (vs[i]?.t)!.v : 0;
}
function written<T extends P>(vs: H<T>[], i: number): number {
  (vs[i]?.t).v = 4;
  const n: number = (vs[i]?.t).v;
  return n;
}
class Rows<T extends P> {
  constructor(private rows: H<T>[]) {}
  first(): number {
    if ((this.rows[0]?.t).v !== null) {
      return (this.rows[0]?.t).v;
    }
    return 0;
  }
}
function concrete(vs: H<P>[], i: number): number {
  return (vs[i]?.t).v !== null ? (vs[i]?.t).v + 1 : 0;
}
function member(o: { p?: H<P> }): number {
  return (o.p?.t)!.v !== null ? (o.p?.t)!.v : 0;
}
function main(): number {
  const p: P = { v: 1, at: (n: number): number => n * 2, w: { u: "x" } };
  const none: P = { v: null, w: {} };
  check(tested([{ t: p }], 0) === 2 && tested([{ t: none }], 0) === 0, "a test");
  check(element([[p]], 0) === 6 && element([[none]], 0) === 0, "an element's method");
  check(deep([{ h: { t: p } }], 0) === "X" && deep([{ h: { t: none } }], 0) === "none", "a member's member");
  check(asserted([{ t: p }], 0) === 1 && asserted([{ t: none }], 0) === 0, "an asserted chain");
  check(new Rows<P>([{ t: p }]).first() === 1 && new Rows<P>([{ t: none }]).first() === 0, "a class's field");
  check(concrete([{ t: p }], 0) === 2 && concrete([{ t: none }], 0) === 0, "the type written out");
  check(member({ p: { t: p } }) === 1 && member({ p: { t: none } }) === 0, "an optional member");
  check(written([{ t: p }], 0) === 4 && p.v === 4, "a write");
  // (JavaScript throws a `TypeError` where the chain finds none.)
  let thrown = "";
  try {
    tested([{ t: p }], 5);
  } catch (e) {
    thrown = "thrown";
  }
  check(thrown === "thrown", "a missing read");
  return failures;
}
