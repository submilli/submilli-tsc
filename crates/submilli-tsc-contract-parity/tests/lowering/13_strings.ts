// result: 0
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function pick(first: string, second: string, take_first: number): string {
  if (take_first > 0) {
    return first;
  }
  return second;
}
function main(): number {
  const apple = "apple";
  let pear = "pear";
  check(pick(apple, pear, 0) === "pear", 1);
  check(pick(apple, pear, 1) === "apple", 2);
  check(pick(apple, pear, 1) !== pear, 3);
  pear = "plum";
  check(pick(apple, pear, 0) === "plum", 4);
  check(pick("", "x", 1) === "", 5);
  return failed;
}
