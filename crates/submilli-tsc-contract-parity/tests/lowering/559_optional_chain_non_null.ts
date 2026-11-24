// result: 0
// `!` inside an optional chain (INT-062): `a?.b!.c` asserts the field
// present where the chain did not stop at `a`; where `a` is nullish the
// chain gives `undefined` and the assertion is not reached.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface Box {
  inner?: { v: number };
}
function value(b: Box | undefined): number | undefined {
  return b?.inner!.v;
}
function main(): number {
  check(value({ inner: { v: 4 } }) === 4, 1);
  check(value(undefined) === undefined, 2);
  const b: Box | undefined = { inner: { v: 5 } };
  check(b?.inner!.v === 5, 3);
  return failed;
}
