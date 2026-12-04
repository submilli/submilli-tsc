// result: 0
// The target of a pattern's element and of a `for…of`'s head is a use of
// the class's outer binding too (I-425, INT-121): JavaScript evaluates the
// target's reference, the class's name first, before the value it is
// given, so a function a static initializer calls throws `ReferenceError`
// there, before an object's getter is read, and once the class is
// defined the same writes run.
let failed = 0;
let log = "";
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function throwsUninitialized(run: () => unknown): boolean {
  try {
    run();
  } catch (e) {
    return e instanceof ReferenceError && e.message === "Cannot access 'D' before initialization";
  }
  return false;
}
class Source {
  get x(): number {
    log += "x";
    return 6;
  }
}
const source = new Source();
function element(): void {
  [D.t] = [5];
}
function property(): void {
  ({ x: D.t } = source);
}
function head(): void {
  for (D.t of [7]) {
    log += "body";
  }
}
function second(): number {
  let g = 0;
  [g, D.t] = [3, 4];
  return g;
}
function accessor(): void {
  [D.s] = [9];
}
class D {
  static t: number = 1;
  static held: number = 0;
  static set s(v: number) {
    D.held = v;
  }
  static early: boolean[] = [
    throwsUninitialized(element),
    throwsUninitialized(property),
    throwsUninitialized(head),
    throwsUninitialized(second),
    throwsUninitialized(accessor),
  ];
}
function main(): number {
  check(D.early.every((threw) => threw), 1);
  check(log === "" && D.t === 1 && D.held === 0, 2);
  element();
  check(D.t === 5, 3);
  property();
  check(D.t === 6 && log === "x", 4);
  head();
  check(D.t === 7 && log === "xbody", 5);
  check(second() === 3 && D.t === 4, 6);
  accessor();
  check(D.held === 9, 7);
  return failed;
}
