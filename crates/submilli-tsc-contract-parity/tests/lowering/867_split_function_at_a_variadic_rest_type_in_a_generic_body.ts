// result: 0
// A function of split parameters (`(s: string, ...xs: B) => number`)
// held, inside a generic body, at a function type whose rest is a
// variadic tuple of the same type parameter (`(...a: [string, ...B]) =>
// number`): JavaScript calls the one function with its arguments one by
// one; the back end passes them packed (the variadic form of SUB-1828,
// I-219, INT-091's behavior review, round 2).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function outer<B extends unknown[]>(g: (s: string, ...xs: B) => number, s: string, ...args: B): number {
  const h: (...a: [string, ...B]) => number = g;
  return h(s, ...args);
}
function main(): number {
  check(outer((s: string, ...xs: number[]) => s.length * 10 + xs.length, "ab", 1, 2, 3) === 23, 1);
  check(outer((s: string) => s.length * 10, "a") === 10, 2);
  return failed;
}
