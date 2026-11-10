// result: 0
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function rank(a: string, b: string): number {
  if (a < b) {
    return 1;
  }
  if (a > b) {
    return 2;
  }
  return 0;
}
function main(): number {
  check(rank("apple", "banana") === 1, 1);
  check(rank("cherry", "banana") === 2, 2);
  check(rank("pear", "pear") === 0, 3);
  check(rank("a", "ab") === 1, 4);
  check(rank("B", "a") === 1, 5);
  check("b" >= "a" && "a" <= "a", 6);
  return failed;
}
