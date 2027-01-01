// result: 0
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function n(x: number): number {
  return x;
}
function main(): number {
  check(n(2) ** n(10) === 1024, 1);
  check(n(2) ** -n(1) === 0.5, 2);
  check(n(-2) ** n(3) === -8, 3);
  check(n(2) ** n(3) ** n(2) === 512, 4);
  check(n(9) ** 0.5 === 3, 5);
  check(n(0) ** n(0) === 1, 6);
  return failed;
}
