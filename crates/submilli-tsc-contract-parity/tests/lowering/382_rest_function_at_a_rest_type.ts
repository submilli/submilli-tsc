// result: 0
// A function of a rest parameter held at a function type of a rest
// parameter after as many parameters (`(x, ...zs) => …` for `(x, ...ys)
// => …`): a call packs its arguments by the type, as the function's own
// rest takes them (INT-037). Also through a union's signature, which has
// the rest parameter of one member.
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
type A = (x: number, y?: number) => number;
type B = (x: number, ...ys: number[]) => number;
function call(f: A | B): number {
  return f(1, 2, 3);
}
function main(): number {
  const r = (x: number, ...zs: number[]): number => x + zs.length * 10;
  const b: B = (x, ...ys) => x + ys.length;
  const held: B = r;
  check(held(1, 2, 3) === 21, 1);
  check(held(1) === 1, 2);
  check(call(b) === 3, 3);
  check(call(r) === 21, 4);
  return failed;
}
