// result: 0
// A closure of fixed parameters held at a function type whose rest
// parameter is a variadic tuple of a type parameter (`(...a: [string,
// ...A]) => …` at `A = [number]`, INT-091): a call packs the tuple of its
// written arguments by the type, as TypeScript reads it, and JavaScript
// gives the closure its arguments one by one (the variadic form of
// SUB-1828, I-219).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function ap<A extends unknown[]>(f: (...a: [string, ...A]) => number, ...a: A): number {
  return f("t", ...a);
}
function main(): number {
  check(ap((s: string, n: number) => s.length + n, 4) === 5, 1);
  check(ap((s: string, n: number, b: boolean) => (b ? s.length + n : 0), 1, true) === 2, 2);
  return failed;
}
