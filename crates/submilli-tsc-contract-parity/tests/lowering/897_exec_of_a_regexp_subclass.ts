// result: 0
// A subclass of `RegExp` that overrides `exec` (INT-071; I-630, SUB-2651):
// JavaScript's `test` and `String.prototype.replace` call the instance's
// `exec`, so the override decides them.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class Never extends RegExp {
  exec(s: string): RegExpExecArray | null {
    return null;
  }
}
function main(): number {
  const e = new Never("a");
  check(e.exec("a") === null, 1);
  check(e.test("a") === false, 2);
  check("a".replace(e, "b") === "a", 3);
  return failed;
}
