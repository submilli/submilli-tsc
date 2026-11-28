// result: 0
// An interface that extends itself under a suppression directive (INT-076,
// I-382): TypeScript resolves no base that reaches back (TS2310, which the
// directive hides), so the interface has its own members alone, as one of
// several declarations and through another interface that it extends.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
// @ts-ignore
interface I extends I {
  a: number;
}
interface J {
  b: number;
}
// @ts-ignore
interface J extends J {
  c: string;
}
// @ts-ignore
interface A extends B {
  a: number;
}
// @ts-ignore
interface B extends A {
  b: number;
}
function sum(b: B): number {
  const a: A = b;
  return a.a + b.b;
}
function main(): number {
  const i: I = { a: 1 };
  check(i.a === 1, 1);
  const j: J = { b: 2, c: "xy" };
  check(j.b + j.c.length === 4, 2);
  check(sum({ a: 3, b: 4 }) === 7, 3);
  const cast = { a: 5 } as I;
  check(cast.a === 5, 4);
  return failed;
}
