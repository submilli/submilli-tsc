// result: 0
// Generic functions whose signatures write a mapped type over their type
// parameter (CD-004, `Type::Mapped`): a change of optional members, a
// read-only view, and an alias of a mapped type; called at an array, a
// string and a number (TypeScript maps an array to an array and a
// primitive to itself).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
type Optional<T> = { [K in keyof T]?: T[K] };
// (PRF-020, D-933) `change` is a read-only view too: a `string[]` holds at
// `readonly (string | undefined)[]`, not at the mutable mapped array.
function keep<T>(base: T, change: { readonly [K in keyof T]?: T[K] }): T {
  return base;
}
function choose<T>(base: T, change: Optional<T>, useChange: boolean): Optional<T> {
  if (useChange) {
    return change;
  }
  return base;
}
function frozen<T>(value: { readonly [K in keyof T]: T[K] }): { readonly [K in keyof T]: T[K] } {
  return value;
}
function main(): number {
  check(keep<string>("a", "b") === "a", 1);
  check(keep<number>(1, 2) === 1, 2);
  check(keep<string[]>("a,b".split(","), "c".split(",")).length === 2, 3);
  check(choose<string>("a", "b", true) === "b", 4);
  check(choose<string>("a", "b", false) === "a", 5);
  check(frozen<string>("xy") === "xy", 6);
  check(frozen<string[]>("d,e,f".split(",")).length === 3, 7);
  return failed;
}
