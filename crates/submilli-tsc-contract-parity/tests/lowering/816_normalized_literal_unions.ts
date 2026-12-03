// result: 0
// A member read of a union with an object literal (INT-119, D-665), which
// TypeScript normalizes: a property the literal lacks is `undefined`
// there, and JavaScript finds none on it.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class C {
  x = 1;
}
function dotted(options?: { a: string }): string | undefined {
  return (options || {}).a;
}
function bracketed(options?: { a: string }): string | undefined {
  return (options ?? {})["a"];
}
function chosen(flag: boolean, o: { x: number }): number | undefined {
  return (flag ? o : { y: 2 }).x;
}
function chained(options?: { a: { n: number } }): number | undefined {
  return (options ?? {}).a?.n;
}
function destructured(options?: { a: string; b?: number }): string {
  const { a = "dflt", b = 7 } = options || {};
  return `${a}${b}`;
}
function plain(options?: { a: string }): string | undefined {
  const { a } = options ?? {};
  return a;
}
function instance(c?: C): number | undefined {
  return (c || {}).x;
}
function primitive(s?: string): number | undefined {
  return (s || {}).length;
}
function guarded(o: { inner: { a: number } | undefined } | undefined): number | undefined {
  return ((o && o.inner) || {}).a;
}
function length(arr?: number[]): number | undefined {
  return (arr || {}).length;
}
function size(map?: Map<string, number>): number | undefined {
  return (map || {}).size;
}
function nested(flag: boolean, o?: { a: number }): number | undefined {
  return (o || (flag ? {} : { b: 1 })).a;
}
function keyed(o: { a: number } | undefined, key: "a"): number | undefined {
  return (o || {})[key];
}
function main(): number {
  check(dotted() === undefined && dotted({ a: "s" }) === "s", 1);
  check(bracketed() === undefined && bracketed({ a: "t" }) === "t", 2);
  check(chosen(false, { x: 1 }) === undefined && chosen(true, { x: 1 }) === 1, 3);
  check(chained() === undefined && chained({ a: { n: 4 } }) === 4, 5);
  check(destructured() === "dflt7" && destructured({ a: "z", b: 1 }) === "z1", 6);
  check(plain() === undefined && plain({ a: "q" }) === "q", 7);
  check(instance() === undefined && instance(new C()) === 1, 8);
  check(primitive() === undefined && primitive("abc") === 3, 9);
  check(guarded(undefined) === undefined && guarded({ inner: { a: 3 } }) === 3, 10);
  check(guarded({ inner: undefined }) === undefined, 11);
  check(length() === undefined && length([5, 6]) === 2, 4);
  check(size() === undefined && size(new Map([["a", 1]])) === 1, 12);
  check(nested(true) === undefined && nested(false) === undefined && nested(true, { a: 4 }) === 4, 13);
  check(keyed(undefined, "a") === undefined && keyed({ a: 2 }, "a") === 2, 14);
  return failed;
}
