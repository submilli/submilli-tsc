// result: 0
// TypeScript's types are structural: a function of the script is a
// `BooleanConstructor`, whose one member is its call signature, and a
// call of the value calls the function, wherever the value moved: an
// initializer, an argument, a result, an assignment, a type argument, a
// bound and its own type argument, and through a function type. Upstream
// defect, row `static-interface-value`: the back end keeps no value of
// such a type and calls the built-in `Boolean`, which gives true.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function never(v: unknown): boolean {
  return false;
}
function call(f: BooleanConstructor, v: unknown): boolean {
  return f(v);
}
function pick(): BooleanConstructor {
  return never;
}
function id<T>(x: T): T {
  return x;
}
function through<T extends BooleanConstructor>(x: T, v: unknown): boolean {
  return x(v);
}
function up<U, T extends U>(x: T, y: U): U {
  return x;
}
const held: BooleanConstructor = never;
let kept = Boolean;
function main(): number {
  check(held(1) === false, 1);
  check(call(never, 1) === false, 2);
  check(pick()(1) === false, 3);
  kept = never;
  check(kept(1) === false, 4);
  check(id<BooleanConstructor>(never)(1) === false, 5);
  check(through(never, 1) === false, 6);
  check(up(never, Boolean)(1) === false, 7);
  const made: () => BooleanConstructor = pick;
  check(made()(1) === false, 8);
  return failed;
}
