// result: 0
// The forms a read off a union with an object literal reaches (INT-119,
// D-665): `delete`, a function value, `?.` on the union and after the read,
// a generic member, a loop, a pattern with a rest, a literal of another
// property.
function del(o?: { a?: number }): boolean {
  return delete (o || {}).a;
}
function called(o?: { a: () => number }): number | undefined {
  const g = (o || {}).a;
  return g ? g() : undefined;
}
function chained(o?: { a: number }): number | undefined {
  return (o || {})?.a;
}
function deep(o?: { a: { b: number } }): number | undefined {
  return (o || {}).a?.b;
}
function generic<T extends { a: number }>(o?: T): number | undefined {
  return (o || {}).a;
}
function looped(o?: { a: number }): number | undefined {
  for (const k of [1]) { const v = (o || {}).a; if (v) return v + k; }
  return undefined;
}
function rested(o?: { a: number; c: number }): number {
  const { a, ...rest } = o || {};
  return (a ?? 0) + Object.keys(rest).length;
}
function other(o?: { a: number; b: string }): number | undefined {
  return (o || { b: "x" }).a;
}
function main(): number {
  let failed = 0;
  const check = (ok: boolean, code: number) => { if (!ok && failed === 0) failed = code; };
  const x: { a?: number } = { a: 1 };
  check(del() === true && del(x) === true && x.a === undefined, 1);
  check(called() === undefined && called({ a: () => 7 }) === 7, 2);
  check(chained() === undefined && chained({ a: 3 }) === 3, 3);
  check(deep() === undefined && deep({ a: { b: 5 } }) === 5, 4);
  check(generic() === undefined && generic({ a: 6 }) === 6, 5);
  check(looped() === undefined && looped({ a: 1 }) === 2, 6);
  check(rested() === 0 && rested({ a: 2, c: 3 }) === 3, 7);
  check(other() === undefined && other({ a: 9, b: "y" }) === 9, 8);
  return failed;
}
