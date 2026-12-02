// result: 0
// An immediately invoked closure called with a spread array literal (a
// tuple of its elements, `getEffectiveCallArguments`): its unannotated
// parameters are typed by the elements, the one the checker counted past
// the arguments optional in its type (INT-109).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function main(): number {
  const a = ((y, z) => z)(...[1, 2]);
  check(a === 2, 1);
  const b = ((y, z, w) => y + w)(1, ...[2, 3]);
  check(b === 4, 2);
  const c = (function (y, z) {
    return y * 10 + z;
  })(...[4, 5]);
  check(c === 45, 3);
  const d = ((y, z) => (z === undefined ? -1 : z))(...[6, 7]);
  check(d === 7, 4);
  return failed;
}
