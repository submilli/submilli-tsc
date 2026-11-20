// result: 0
// A nested function's parameter that the checker narrows, read in a
// closure the function makes (INT-021, INT-037): a defaulted one, an
// optional one, one of a union.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function main(): number {
  function defaulted(x = 2): number {
    const h = (): number => x * 3;
    return h();
  }
  function optional(x?: number): number {
    const h = (): number => (x === undefined ? 0 : x);
    return h();
  }
  function union(x: number | string): number {
    const h = (): number => (typeof x === "string" ? 6 : x);
    return h();
  }
  check(defaulted() === 6 && defaulted(1) === 3, 1);
  check(optional() === 0 && optional(4) === 4, 2);
  check(union("a") === 6 && union(5) === 5, 3);
  return failed;
}
