// result: 0
// A function or a closure of a rest parameter of a tuple's type as a value
// (INT-044, D-315): its value is of its own rest parameter, held at the
// type TypeScript reads it as (the tuple's elements as parameters) or at
// a wider rest type, and a call through either passes the written
// arguments into its tuple, as JavaScript does (a call through a wider
// type passes more than the tuple holds).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function k2(...args: [number, number]): number {
  return args.length * 10 + args[0] + args[1];
}
function apply(f: (a: number, b: number) => number): number {
  return f(1, 2);
}
function main(): number {
  const w: (...xs: number[]) => number = k2;
  check(w(1, 2, 3) === 33, 1);
  const fixed: (a: number, b: number) => number = k2;
  check(fixed(1, 2) === 23, 2);
  check(apply(k2) === 23, 3);
  const q = (...args: [number, number]): number => args[0] - args[1];
  const h: (a: number, b: number) => number = q;
  check(h(5, 2) === 3, 4);
  check(apply(q) === -1, 5);
  check([3].map((x) => k2(x, x))[0] === 26, 6);
  return failed;
}
