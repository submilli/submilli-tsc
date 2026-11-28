// result: 0
// A built-in's member, or an array's or a string's, by a key of a type
// parameter whose bound is one name (INT-089, I-442): the member of that
// name, of its type.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function kind<K extends "get">(t: Map<string, number>, k: K): string {
  return typeof t[k];
}
function size<K extends "size">(t: Map<string, number>, k: K): number {
  return t[k] * 2;
}
function got<K extends "get">(t: Map<string, number>, k: K): number {
  return t[k]("a") ?? -1;
}
function lengthOf<K extends "length">(xs: number[], k: K): number {
  const v = xs[k];
  return v + 1;
}
function chars<K extends "length">(s: string, k: K): string {
  return String(s[k]);
}
function at<K extends "at">(xs: number[], k: K): number {
  return xs[k](0) ?? -1;
}
function fixed<K extends "size">(t: Map<string, number>, k: K): string {
  return t[k].toFixed(1) + `${t[k]}` + (t[k] > 0 ? "p" : "z");
}
function chained<K extends "length">(xs: number[] | undefined, k: K): number | undefined {
  return xs?.[k];
}
function chainedGeneric<T extends number[], K extends "length">(t: T | undefined, k: K): number {
  return t?.[k] ?? -1;
}
function chainedMap<T extends Map<string, number>, K extends "size">(
  t: T | undefined,
  k: K,
): number | undefined {
  return t?.[k];
}
function main(): number {
  const t = new Map<string, number>();
  t.set("a", 5);
  check(kind(t, "get") === "function", 1);
  check(size(t, "size") === 2, 2);
  check(got(t, "get") === 5, 3);
  check(lengthOf([1, 2, 3], "length") === 4, 4);
  check(chars("abcd", "length") === "4", 5);
  check(at([7], "at") === 7, 6);
  check(fixed(t, "size") === "1.01p", 7);
  check(chained([1, 2], "length") === 2, 8);
  check(chained(undefined, "length") === undefined, 9);
  check(chainedGeneric([1, 2, 3], "length") === 3, 10);
  check(chainedGeneric(undefined, "length") === -1, 11);
  check(chainedMap(t, "size") === 1, 12);
  check(chainedMap(undefined, "size") === undefined, 13);
  return failed;
}
