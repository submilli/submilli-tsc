// result: 0
// Element reads of an intersection or a union generic through its
// variadic tuples alone, read by index as their tuples are, and spreads
// of a variadic tuple into an array literal, whose elements the literal
// holds (INT-091's review, round 1).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
// (PRF-020, D-933) readonly constraints: `tagged`, `first` and `second` are
// instantiated with tuples, which a mutable array constraint rejects
// (`array-invariance`).
function tagged<U extends readonly string[]>(t: [number, ...U] & { tag?: string }, i: number): string {
  return String(t[i]) + String(t[0]) + t.length;
}
type Tagged<U extends readonly string[]> = [number, ...U] & { tag?: string };
function first<U extends readonly string[]>(t: Tagged<U>): number {
  return t[0] + 1;
}
function second<U extends readonly string[], V extends readonly number[]>(t: [number, ...U] | [string, ...V]): string {
  return String(t[1]);
}
function appended<V extends number[]>(a: [string, ...V]): number {
  const c = [...a, 0];
  return c.length + (c[c.length - 1] === 0 ? 10 : 0);
}
function joined<V extends string[]>(t: [number, ...V]): string {
  const c = [0, ...t];
  const d = [...t, true];
  return c.join(",") + "|" + d.join(",");
}
function main(): number {
  check(tagged<["a", "b"]>([1, "a", "b"], 2) === "b13", 1);
  check(first<["a"]>([4, "a"]) === 5, 2);
  check(second<["a"], [2]>([1, "a"]) === "a", 3);
  check(second<["a"], [2]>(["s", 2]) === "2", 4);
  check(appended(["a", 1, 2]) === 14, 5);
  check(joined([1, "a"]) === "0,1,a|1,a,true", 6);
  return failed;
}
