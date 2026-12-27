// result: 0
// `k = xs[5] ?? null` narrows `k` to `number` by TypeScript's type of the
// check, which leaves the `null` out: `k ?? 5` keeps its right operand, so it
// is JavaScript's 5 where the element is missing (I-725, PRF-034).
let failed = 0;
function check(got: unknown, expected: unknown, id: number): void {
  if (got !== expected) {
    console.log(id, String(got));
    failed = failed === 0 ? id : failed;
  }
}
let K: number | null = 0;
let G: number | undefined = 1;
function local(xs: number[]): number {
  let k: number | null = 0;
  k = xs[1] ?? null;
  return k ?? 5;
}
function global(xs: number[]): number {
  K = xs[1] ?? null;
  return K ?? 5;
}
function initialized(xs: number[]): number {
  const k: number | null = xs[1] ?? null;
  return k ?? 5;
}
function stored(xs: number[]): number {
  G = xs[1];
  let k: number | null = 0;
  k = G ?? null;
  return k ?? 5;
}
function main(): number {
  check(local([1]), 5, 1);
  check(local([1, 2]), 2, 2);
  check(global([1]), 5, 3);
  check(global([1, 2]), 2, 4);
  check(initialized([1]), 5, 5);
  check(initialized([1, 2]), 2, 6);
  check(stored([1]), 5, 7);
  check(stored([1, 2]), 2, 8);
  return failed;
}
