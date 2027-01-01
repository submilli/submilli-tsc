// result: 0
// Names with Unicode escapes, and characters TypeScript's `ID_Continue`
// allows.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
const ab = 1;
const c\u{64} = 2;
function a゛(): number {
  return ab + cd;
}
function main(): number {
  check(ab === 1, 1);
  check(cd === 2, 2);
  check(a゛() === 3, 3);
  return failed;
}
