// result: 0
// A generic function's result that is a union with its type parameter,
// or the parameter's refinement `T & {}`: the value comes back as the
// call's type, a boolean, a number and a string among them.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function orBoolean<T>(x: T): T | boolean {
  return x;
}
function orTrue<T>(x: T): T | true {
  return x;
}
function orUndefined<T>(x: T): T | undefined {
  return x;
}
function present<T>(x: T & {}): T & {} {
  return x;
}
function main(): number {
  check(String(orBoolean<boolean>(true)) === "true", 1);
  check(String(orBoolean<number>(1.5)) === "1.5", 2);
  check(String(orBoolean<string>("s")) === "s", 3);
  check(String(orTrue<false>(false)) === "false", 4);
  check(String(orUndefined<boolean>(false)) === "false", 5);
  check(String(orUndefined<number>(2)) === "2", 6);
  check(String(present<boolean>(true)) === "true", 7);
  check(String(present<true>(true)) === "true", 8);
  check(String(present<number>(3)) === "3", 9);
  check(String(present<string>("p")) === "p", 10);
  check(String(present<boolean | undefined>(false)) === "false", 11);
  const b: boolean = "ab".startsWith("a");
  check(String(present(b)) === "true", 12);
  return failed;
}
