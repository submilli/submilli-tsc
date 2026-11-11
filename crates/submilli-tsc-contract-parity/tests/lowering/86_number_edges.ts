// result: 0
// Math.round at a tie, and Number of a text with one sign. (Math.round
// where `x + 0.5` rounds: script 97; Number of two signs: script 98;
// parseInt of a long integer: script 99.)
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function main(): number {
  check(Math.round(2.5) === 3, 1);
  check(Math.round(-2.5) === -2, 2);
  check(Number("+1") === 1, 3);
  check(Number("-1") === -1, 4);
  check(parseInt("1234567890") === 1234567890, 5);
  return failed;
}
