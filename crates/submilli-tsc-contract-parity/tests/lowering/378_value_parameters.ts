// result: 0
// Calls of function values whose types have optional or rest parameters
// (INT-037): a variable's, a property's (INT-030 calls a field's function
// by `CallClosure`), an element's, a union's and a bound's.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
type F = (a: number, b?: number) => number;
interface Box {
  f: (a: number, ...more: number[]) => number;
  g: (s?: string) => string;
}
function call(f: F | ((a: number, b?: number) => string)): string {
  return String(f(1));
}
function bound<T extends F>(f: T): number {
  return f(2) + f(2, 3);
}
function main(): number {
  const g: F = (a, b) => (b === undefined ? a : a * b);
  const box: Box = { f: (a, ...more) => a + more.length, g: (s = "d") => s + "!" };
  const fs: F[] = [g];
  check(g(3) === 3, 1);
  check(g(3, 4) === 12, 2);
  check(box.f(1) === 1, 3);
  check(box.f(1, 7, 8) === 3, 4);
  check(box.g() === "d!" && box.g("x") === "x!", 5);
  check(fs[0](5) === 5 && fs[0](5, 2) === 10, 6);
  check(call(g) === "1", 7);
  check(call((a, b) => String(b)) === "undefined", 8);
  check(bound(g) === 2 + 6, 9);
  const fallback: (n?: number) => number = (n = 7) => n;
  check(fallback() === 7 && fallback(1) === 1, 10);
  return failed;
}
