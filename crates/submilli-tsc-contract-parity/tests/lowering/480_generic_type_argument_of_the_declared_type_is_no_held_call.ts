// result: 0
// A call whose type argument is the generic function type the place is
// declared with (its own type parameters bound inside it) names nothing
// free at the call: no held call of row `generic-value-conversions`
// (INT-051, D-347), it runs as TypeScript means it: a declaration, an
// arrow and a local alias, at an initializer and as an argument.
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
function ident<T>(x: T): T {
  return x;
}
const arrow = <T,>(x: T): T => x;
function memo<F>(f: F): F {
  return f;
}
function use(f: typeof ident): number {
  return f(1);
}
function main(): number {
  const g: typeof ident = id(ident);
  check(g(3) === 3 && g("s") === "s", 1);
  const m: typeof ident = memo(ident);
  check(m(4) === 4, 2);
  const a: typeof arrow = id(arrow);
  check(a(5) === 5, 3);
  check(use(id(ident)) === 1, 4);
  type Id2 = <T>(x: T) => T;
  const myId: Id2 = (x) => x;
  const l: Id2 = id(myId);
  check(l(6) === 6 && l("t") === "t", 5);
  return failed;
}
