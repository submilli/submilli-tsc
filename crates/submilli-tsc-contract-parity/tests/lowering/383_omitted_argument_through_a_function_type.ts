// result: 0
// A call through a function type that leaves an optional argument out
// (INT-037): the call passes `undefined` for it and keeps the written
// arguments in `authored_arguments`, and JavaScript calls the function
// with the written ones alone, which `Number` and `String` tell from an
// explicit `undefined`.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function number(f: (v?: string) => number): number {
  return f();
}
function text(f: (v?: unknown) => string): string {
  return f();
}
function main(): number {
  check(number(Number) === 0, 1);
  check(text(String) === "", 2);
  const s: (v?: unknown) => string = String;
  check(s() === "", 3);
  check(s(undefined) === "undefined", 4);
  check(number((v?: string) => (v === undefined ? 7 : 8)) === 7, 5);
  return failed;
}
