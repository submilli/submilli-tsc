// result: 0
// A script's enum member of `-0` holds `0`, as TypeScript's emit writes
// it (checked with tsc's output under node: node's type stripping
// inlines enum members otherwise).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
enum F {
  Z = -0,
  N = -1,
}
function main(): number {
  check(1 / F.Z === Infinity, 1);
  check(F.N === -1, 2);
  return failed;
}
