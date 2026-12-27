// result: 0
// A function type whose rest parameter is a tuple's (INT-044, D-316): a
// closure's inferred type, a function's value held in a `const`, and a
// parameter's written type keep the tuple, so a call through them packs
// the written arguments and the closure's tuple holds what JavaScript
// passes (found by INT-044's review, round 1).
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
  return args.length;
}
function run(f: (...args: [number, number?]) => number, t: [number]): number {
  return f(...t) * 10 + f(1) + f(1, 2) * 100;
}
function main(): number {
  const q = (...args: [number, number?]): number => args.length;
  check(q(1) === 1 && q(1, 2) === 2, 1);
  const t: [number] = [1];
  const o: [number, number?] = [1];
  check(q(...t) * 100 + q(...[1, 2]) * 10 + q(...o) === 121, 2);
  const g = k;
  check(g(...t) * 10 + g(1) === 11, 3);
  check(run(q, t) === 211, 4);
  check(run((...args) => args.length, t) === 211, 5);
  return failed;
}
