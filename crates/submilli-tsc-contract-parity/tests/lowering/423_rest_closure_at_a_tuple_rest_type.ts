// result: 0
// A closure of a rest parameter held at a function type whose rest
// parameter is a tuple's (`(...args) => …` for `(...args: [number,
// string]) => …`; INT-044, D-316): a call packs the tuple of its written
// arguments by the type, as TypeScript reads it, and the closure's rest
// is that tuple, as JavaScript gives it.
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
type H = (...args: [number, string?]) => number;
function run(h: H): number {
  return h(1) * 10 + h(1, "a");
}
function main(): number {
  const h: (...args: [number, string]) => string = (...args) => args[1] + String(args[0]);
  check(h(1, "x") === "x1", 1);
  check(run((...args) => args.length) === 12, 2);
  return failed;
}
