// result: 0
// Generic functions whose signatures write a conditional type over their
// type parameter (CD-004, `Type::Conditional`), one with a name that
// `infer` declares, and an alias of a conditional type: each call is of
// the branch TypeScript picks at its type arguments.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
type IsText<T> = T extends string ? number : boolean;
function pick<T>(x: T, y: T extends string ? number : boolean): T extends string ? number : boolean {
  return y;
}
function tagged<T>(x: T, y: IsText<T>): IsText<T> {
  return y;
}
type Element<T> = T extends (infer U)[] ? U : never;
// (PRF-020, D-933) the constraint is `readonly unknown[]`: a mutable
// `string[]` does not satisfy a mutable `unknown[]`.
function element<T extends readonly unknown[]>(xs: T, e: Element<T>): Element<T> {
  return e;
}
function main(): number {
  check(pick("a", 3) === 3, 1);
  check(pick(1, true) === true, 2);
  check(tagged<string>("a", 7) === 7, 3);
  check(tagged<number>(1, false) === false, 4);
  check(element("a,b".split(","), "c") === "c", 5);
  check(element<string[]>("x".split(","), "y") === "y", 6);
  return failed;
}
