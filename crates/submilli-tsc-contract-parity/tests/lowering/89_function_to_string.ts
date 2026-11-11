// result: 0
// A function's toString, and String of it, give the function's source
// text (ECMA-262, Function.prototype.toString). Upstream defect, row
// `function-to-string`: the back end gives `[object Function]`.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function twice(n: number): number {
  return n * 2;
}
function main(): number {
  const f = twice;
  check(f.toString().startsWith("function twice("), 1);
  check(String(f).startsWith("function twice("), 2);
  check(f.toString().includes("return n * 2;"), 3);
  return failed;
}
