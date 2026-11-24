// result: 0
// A member decided by the value inside an optional chain (INT-062,
// INT-030's `dispatch`): `x?.length` of a `string | string[] |
// undefined` reads a string's or an array's `length`, and a method of a
// `number | string | undefined` is the number's or the string's.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function size(x: string | string[] | undefined): number | undefined {
  return x?.length;
}
function text(x: number | string | undefined): string | undefined {
  return x?.toString();
}
function bound<T extends string | number[]>(x: T | undefined): number | undefined {
  return x?.length;
}
function main(): number {
  check(size("abc") === 3, 1);
  check(size(["a", "b"]) === 2, 2);
  check(size(undefined) === undefined, 3);
  check(text(12) === "12", 4);
  check(text("q") === "q", 5);
  check(text(undefined) === undefined, 6);
  check(bound("four") === 4, 7);
  check(bound([1, 2, 3]) === 3, 8);
  check(bound(undefined) === undefined, 9);
  return failed;
}
