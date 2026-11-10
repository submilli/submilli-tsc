// result: 0
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
const one = 1;
const two: 2 = 2;
function addOne(n: number): number {
  return n + one;
}
function three(): 3 {
  return 3;
}
function main(): number {
  const six: number = 6;
  check(addOne(two) === 3, 1);
  check(addOne(three()) === 4, 2);
  check(two + three() + six === 11, 3);
  check(one === 1, 4);
  return failed;
}
