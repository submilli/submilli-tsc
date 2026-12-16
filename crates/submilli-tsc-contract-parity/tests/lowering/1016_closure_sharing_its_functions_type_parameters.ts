// result: 0
// A closure inside a generic function whose type it takes (`const b:
// typeof id = (y) => …` in `id`) shares the function's type parameter
// (TypeScript's `assignContextualParameterTypes`): the lowering names the
// closure's afresh, and a closure inside it lists both in scope, the
// function's by its own name (PRF-017; an internal failure before). Each
// closure here reads only values of its own instance, so no reference is
// row `shared-contextual-type-parameters`'s (O-143).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function id<T>(x: T): T {
  const b: typeof id = (y) => {
    const k = () => y;
    return k();
  };
  return b(x);
}
function pair<T>(x: T): T[] {
  const b: typeof pair = (y) => {
    const k = (): typeof y => y;
    return [k(), y];
  };
  return b(x);
}
function main(): number {
  check(id(3) === 3, 1);
  check(id("s") === "s", 2);
  const two = pair(4);
  check(two.length === 2 && two[0] === 4 && two[1] === 4, 3);
  return failed;
}
