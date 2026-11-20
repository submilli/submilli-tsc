// result: 0
// A closure of fixed parameters held at a function type whose rest
// parameter is a tuple's, which TypeScript takes (`(a, b) => …` for
// `(...args: [number, string]) => …`; INT-044, D-316): a call packs the
// tuple of its written arguments by the type, as TypeScript reads it, and
// JavaScript gives the closure its arguments one by one.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
type H = (...args: [number, string?]) => number;
function run(h: H): number {
  return h(1) * 10 + h(1, "a");
}
function main(): number {
  const h: (...args: [number, string]) => string = (a, b) => b + String(a);
  check(h(1, "x") === "x1", 1);
  check(run((a, b) => (b === undefined ? 1 : 2)) === 12, 2);
  return failed;
}
