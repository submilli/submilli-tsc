// result: 0
// A `?.` call through a cast of an interface's optional method (INT-084,
// D-502, I-415): the member's value is held and tested, as `a.m?.(3)`'s
// is, and called with its receiver through the cast's view; the receiver
// runs once.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface I {
  m?(x: number): number;
}
let reads = 0;
const a: I = {
  m(x: number): number {
    return x * 2 + 4;
  },
};
const b: I = {};
function get(i: I): I {
  reads++;
  return i;
}
function main(): number {
  check((a.m as ((x: number) => number) | undefined)?.(3) === 10, 1);
  check((b.m as ((x: number) => number) | undefined)?.(3) === undefined, 2);
  check((get(a).m as ((x: number) => unknown) | undefined)?.(1) === 6, 3);
  check((get(b).m as ((x: number) => unknown) | undefined)?.(1) === undefined, 4);
  check(reads === 2, 5);
  return failed;
}
