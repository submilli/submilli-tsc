// result: 0
// `delete` of an optional property (INT-035, CD-009) of receivers of
// every kind of read: a global, an element, a property, a non-null
// assertion, a type parameter's value, and by keys of every literal form:
// a number (its canonical name), a template, an enum's member (run after
// the receiver), an escaped name (`\u0070`).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
enum E {
  P = "p",
}
type P = { p?: number; q?: { p?: number } };
let g: P = { p: 1 };
function clear<T extends P>(t: T): boolean {
  return delete t.\u0070;
}
function has(o: P): boolean {
  return "p" in o;
}
function main(): number {
  check(delete g.p && !has(g), 1);
  const xs: P[] = [{ p: 2 }, { p: 3 }];
  check(delete xs[1].p && has(xs[0]) && !has(xs[1]), 2);
  const o: P = { q: { p: 4 } };
  check(delete o.q!.p && o.q !== undefined && !("p" in o.q), 3);
  const n: { 1?: string; "x y"?: string } = { 1: "a", "x y": "b" };
  check(delete n[1.0] && !("1" in n) && delete n[`x y`] && Object.keys(n).length === 0, 4);
  const e: P = { p: 5 };
  check(delete e[E.P] && !has(e), 5);
  const u: P = { p: 6 };
  check(clear(u) && !has(u), 6);
  // As statements.
  g.p = 7;
  delete g.p;
  check(!has(g), 7);
  g.p = 8;
  delete g["p"];
  check(!has(g) && delete g.p && delete g["p"], 8);
  return failed;
}
