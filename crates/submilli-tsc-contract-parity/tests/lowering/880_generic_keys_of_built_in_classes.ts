// result: 0
// An element by a key of a type parameter off a built-in class's instance
// (row `class-generic-key`): `RegExp` and `Temporal.Duration`, interfaces
// beside their values (D-703), the read-only views and `Set` (INT-123's
// rust review, round 6), read and written (`RegExp`'s `lastIndex`,
// refused at the base), and a method by such a key called or tested
// (round 7).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function regexp<K extends "lastIndex">(r: RegExp, k: K): number {
  return r[k];
}
function written<K extends "lastIndex">(r: RegExp, k: K): number {
  r[k] = 3;
  r[k] += 2;
  return r.lastIndex;
}
function called<K extends "test">(r: RegExp, k: K): boolean {
  return r[k]("aa") && typeof r[k] === "function";
}
function duration<K extends "years">(d: Temporal.Duration, k: K): number {
  return d[k];
}
function view<K extends "size">(s: ReadonlySet<number>, k: K): number {
  return s[k];
}
function mapView<K extends "size">(m: ReadonlyMap<string, number>, k: K): number {
  return m[k];
}
function main(): number {
  const r = /a/g;
  r.lastIndex = 3;
  check(regexp(r, "lastIndex") === 3, 1);
  check(written(/b/g, "lastIndex") === 5, 5);
  check(called(/a/, "test"), 6);
  check(!called(/b/, "test"), 7);
  check(duration(Temporal.Duration.from({ years: 2 }), "years") === 2, 2);
  check(view(new Set<number>([1, 2]), "size") === 2, 3);
  check(mapView(new Map<string, number>([["a", 1]]), "size") === 1, 4);
  return failed;
}
