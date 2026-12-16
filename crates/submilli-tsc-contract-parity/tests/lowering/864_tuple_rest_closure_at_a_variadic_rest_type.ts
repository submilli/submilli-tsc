// result: 0
// A closure of a tuple's rest parameter held at a function type whose rest
// parameter is a variadic tuple of a type parameter (`(...a: [string,
// ...A]) => …` at `A = [number]`, INT-091): a call packs the tuple of its
// written arguments by the type, as TypeScript reads it, into the
// closure's rest.
// A function of fixed parameters there is rejected since PRF-018 (row
// `rest-and-overrides`, O-35(b), D-918): a function type of a rest
// parameter is satisfied only by a function of as many declared
// parameters, the last a rest too.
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
  check(ap((...a: [string, number]) => a[0].length + a[1], 4) === 5, 1);
  check(ap((...a: [string, number, boolean]) => (a[2] ? a[0].length + a[1] : 0), 1, true) === 2, 2);
  return failed;
}
