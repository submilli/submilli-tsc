// result: 0
// `Object.values` and `Object.entries` of an object whose members may be left out (row
// `optional-member-values`, O-1136, PRF-471): each use takes the `undefined` that such a
// member may hold, or leaves it out, with Node's result.
let failed = 0;
function check(id: number, actual: string, expected: string): void {
  if (actual !== expected) {
    console.log(`${id}: ${actual}`);
    if (failed === 0) {
      failed = id;
    }
  }
}
type O = { a?: number; b: number };
const held: O = { a: undefined, b: 1 };
const left: O = { b: 1 };
const full: O = { a: 2, b: 1 };
function total(o: O): number {
  return Object.values(o)
    .filter((v) => v !== undefined)
    .reduce((t, n) => t + n, 0);
}
check(1, `${total(held)},${total(left)},${total(full)}`, "1,1,3");
check(2, `${Object.values(held).length},${Object.values(left).length}`, "2,1");
function pairs(o: O): [string, number][] {
  return Object.entries(o).filter((e): e is [string, number] => e[1] !== undefined);
}
check(3, JSON.stringify([pairs(held), pairs(full)]), '[[["b",1]],[["a",2],["b",1]]]');
function query(o: { page?: string; q: string }): string {
  return Object.entries(o)
    .map(([k, v]) => `${k}=${v}`)
    .join("&");
}
check(4, query({ page: undefined, q: "x" }), "page=undefined&q=x");
check(5, query({ q: "x" }), "q=x");
function encoded(o: { page?: string; q: string }): string {
  const parts: string[] = [];
  for (const [k, v] of Object.entries(o)) {
    if (v === undefined) {
      continue;
    }
    parts.push(k + "=" + encodeURIComponent(v));
  }
  return parts.join("&");
}
check(6, encoded({ page: undefined, q: "a b" }), "q=a%20b");
function listed<T>(o: { first?: T; second: T }): number {
  let there = 0;
  for (const v of Object.values(o)) {
    if (v !== undefined) {
      there++;
    }
  }
  return there;
}
check(7, `${listed({ first: undefined, second: "x" })},${listed({ first: "y", second: "x" })}`, "1,2");
function bounded<T extends O>(o: T): number {
  return Object.values(o).reduce((t: number, v) => t + (v ?? 10), 0);
}
check(8, `${bounded(held)},${bounded(left)}`, "11,1");
function either(o: O | { c: number }): string {
  return Object.values(o)
    .map((v) => typeof v)
    .join();
}
check(9, `${either(held)};${either({ c: 1 })}`, "undefined,number;number");
function spread(c: boolean): string {
  return Object.values({ b: 1, ...(c ? { a: 2 } : {}) })
    .map((v) => v ?? 0)
    .sort()
    .join();
}
check(10, `${spread(true)};${spread(false)}`, "1,2;1");
function given(o: O): number {
  return Object.values({ ...o, a: o.a ?? 5 }).reduce((t, n) => t + n, 0);
}
check(11, `${given(held)},${given(left)},${given(full)}`, "6,6,3");
check(12, JSON.stringify(Object.fromEntries(pairs(held))), '{"b":1}');
function record(o: O): string {
  const r: Record<string, number> = o;
  return Object.keys(r).join();
}
check(13, record(held), "a,b");
function main(): number {
  return failed;
}
