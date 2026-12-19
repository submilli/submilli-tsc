// result: 0
// A function of split parameters (`(s: string, ...xs: B) => number`)
// held, inside a generic body, at a function type of as many parameters
// whose rest is of the same type parameter (INT-091's behavior review,
// round 2): JavaScript calls the one function with its arguments, its
// rest the ones after `s`. At a variadic tuple's rest (`(...a: [string,
// ...B]) => number`) it is rejected since PRF-018 (row
// `rest-and-overrides`, O-35(b), D-918).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
// (PRF-020, D-933) a readonly bound: `B` escapes into `g`, and the tuple
// inferred for it fails a mutable `unknown[]` bound (`array-invariance`).
function outer<B extends readonly unknown[]>(g: (s: string, ...xs: B) => number, s: string, ...args: B): number {
  const h: (t: string, ...ys: B) => number = g;
  return h(s, ...args);
}
function main(): number {
  check(outer((s: string, ...xs: number[]) => s.length * 10 + xs.length, "ab", 1, 2, 3) === 23, 1);
  check(outer((s: string, ...xs: string[]) => s.length * 10 + xs.length, "a") === 10, 2);
  return failed;
}
