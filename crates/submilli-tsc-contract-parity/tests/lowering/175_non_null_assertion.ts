// result: 0
// `x!` on a value that is there (INT-006): the value.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function len(s: string | null): number {
  return s!.length;
}
function pass(s: string): string {
  return s!;
}
function und(n: number | undefined): number {
  return n! + 1;
}
function main(): number {
  check(len("abcd") === 4, 1);
  check(pass("x") === "x", 2);
  check(und(1) === 2, 3);
  return failed;
}
