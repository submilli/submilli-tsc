// result: 0
// A function of a rest parameter of a tuple with an optional element held
// at the type TypeScript reads it as, `(a: number, b?: string) => number`
// (INT-044): a call that leaves the optional argument out passes
// `undefined` for it, keeping the written arguments in
// `authored_arguments` (INT-037), and JavaScript gives the function the
// written ones alone: its tuple has one element.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function k(...args: [number, string?]): number {
  return args.length * 10 + args[0];
}
function main(): number {
  const g: (a: number, b?: string) => number = k;
  check(g(1) === 11, 1);
  check(g(1, "x") === 21, 2);
  return failed;
}
