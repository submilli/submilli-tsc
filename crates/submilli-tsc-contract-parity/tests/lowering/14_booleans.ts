// result: 0
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
const ready: boolean = true;
function positive(n: number): boolean {
  if (n > 0) {
    return true;
  }
  return false;
}
function same(a: boolean, b: boolean): boolean {
  return a === b;
}
function main(): number {
  let flag: boolean = false;
  const always = true;
  check(positive(1), 1);
  check(!positive(-2), 2);
  check(same(positive(1), !positive(-2)), 3);
  check(!same(true, false), 4);
  check(!positive(-2) === !false, 5);
  check(positive(3) !== positive(-3), 6);
  check(same(ready, always), 7);
  return failed;
}
