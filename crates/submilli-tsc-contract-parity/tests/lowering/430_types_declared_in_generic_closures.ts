// result: 0
// A type declared in a generic closure (INT-038): lifted to the script's
// types with the closure's type parameters and those of the function
// around it, each written there by the declaration's names and at its
// uses by the closure's.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function outer<U>(u: U): number {
  const g = <T>(x: T): number => {
    type P = [T, U];
    const p: P = [x, u];
    return p.length;
  };
  return g(1);
}
function main(): number {
  function twice<T>(x: T): number {
    type B = T[];
    const b: B = [x, x];
    return b.length;
  }
  check(twice("a") === 2, 1);
  const boxed = <T>(x: T): number => {
    type Box = { v: T };
    const b: Box = { v: x };
    return b.v === x ? 1 : 0;
  };
  check(boxed(3) === 1, 2);
  check(outer("u") === 2, 3);
  return failed;
}
