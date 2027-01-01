// result: 0
// A literal-typed value compared with negated literals, in parentheses or
// not, and `+` on a literal.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function one(): 1 {
  return 1;
}
function minusOne(): -1 {
  return -1;
}
function main(): number {
  check(!(one() === -(1)), 1);
  check(minusOne() === -1, 2);
  check(minusOne() === -(1), 3);
  check(+1 === one(), 4);
  const p = +2;
  check(p + one() === 3, 5);
  return failed;
}
