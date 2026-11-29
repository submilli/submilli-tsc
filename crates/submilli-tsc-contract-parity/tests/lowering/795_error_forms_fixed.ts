// result: 0
// The error-free forms of INT-094's programs with errors (I-455, I-457,
// I-458), which lower as at the base: a call of a parenthesized chain under
// `!`, a value of a call of no argument error read through a name, an
// evolving `let`, a `for…of` head, a generic call's inferred type
// arguments, a closure returned from a body of no written return type.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
type H = { at?: (i: number) => number };
function callAt(x: { h: H } | undefined): number {
  return (x?.h.at!)(1);
}
const f = (x: number): number => x + 1;
function k(n: number): number {
  return n * 2;
}
function defaulted(p = k(3)): number {
  return p + 1;
}
const fromCall = k(4);
const pair = [fromCall, 1];
function maker() {
  return (x: number) => x * 3;
}
const holder = { maker };
function main(): number {
  check(callAt({ h: { at: (i: number) => i + 10 } }) === 11, 1);
  check(defaulted() === 7 && defaulted(1) === 2, 2);
  check(pair[0] === 8 && pair.length === 2, 3);
  let v;
  v = f(1);
  const o = { v };
  check(o.v === 2, 4);
  let sum = 0;
  for (const e of [f(1), f(2)]) {
    const w = { e };
    sum = sum + w.e;
  }
  check(sum === 5, 5);
  for (const [a, b] of [[f(3), f(4)]]) {
    sum = sum + a + b;
  }
  check(sum === 14, 6);
  const m = new Map([[1, f(5)]]);
  check(m.get(1) === 6, 7);
  const r = [1, 2].map(() => f(6));
  check(r.length === 2 && r[0] === 7 && r[1] === 7, 8);
  check(holder.maker()(2) === 6, 9);
  return failed;
}
