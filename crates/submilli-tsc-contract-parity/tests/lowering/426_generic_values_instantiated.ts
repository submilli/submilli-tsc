// result: 0
// A generic function value converted to a plain function type where it
// flows (INT-038): an argument of a call that infers (`map`), of a plain
// parameter, an annotated initializer, an assignment, a return and a
// default, each an `InstantiateFunction` at the type arguments the checker
// instantiates it at.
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
  return x;
}
function wrap<T>(x: T): T[] {
  return [x];
}
function apply(g: (x: number) => number, v: number): number {
  return g(v);
}
function applyText(g: (x: string) => string[], v: string): string {
  return g(v)[0];
}
function give(): (x: string) => string {
  return id;
}
function withDefault(g: (x: number) => number = id): number {
  return g(8);
}
let later: (x: boolean) => boolean = (x) => !x;
function main(): number {
  check([1, 2].map(id).length === 2, 1);
  check([1, 2].map(id)[1] === 2, 2);
  check(apply(id, 4) === 4, 3);
  check(applyText(wrap, "t") === "t", 4);
  const f: (x: number) => number = id;
  check(f(3) === 3, 5);
  later = id;
  check(later(true), 6);
  check(give()("g") === "g", 7);
  check(withDefault() === 8, 8);
  check(["a", "b"].map(wrap).join() === "a,b", 9);
  return failed;
}
