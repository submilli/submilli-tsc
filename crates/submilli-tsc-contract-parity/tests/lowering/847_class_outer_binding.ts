// result: 0
// A class's name outside its body is its outer binding, initialized once
// the class is defined, after its static initializers and blocks (I-425,
// INT-121): a function a static initializer calls that reads a static,
// calls a static method, constructs the class, writes a static or tests
// `instanceof` throws `ReferenceError: Cannot access 'D' before
// initialization` there (after the left operand of `instanceof`), and the
// same code after the class is defined runs; inside the body the inner
// binding is initialized throughout.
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
function readT(): number {
  return D.t;
}
function callM(): number {
  return D.m();
}
function make(): number {
  return new D().v;
}
function put(): number {
  D.t = 7;
  return D.t;
}
function bump(): void {
  D.t += 1;
}
function left(): object {
  log += "left";
  return {};
}
function test(): boolean {
  return left() instanceof D;
}
class D {
  v: number = 3;
  static t: number = 1;
  static m(): number {
    return 2;
  }
  static inner: number = D.t + D.m() + new D().v;
  static early: boolean[] = [
    throwsUninitialized(readT),
    throwsUninitialized(callM),
    throwsUninitialized(make),
    throwsUninitialized(put),
    throwsUninitialized(bump),
    throwsUninitialized(test),
  ];
  static {
    D.t = 10;
  }
}
function main(): number {
  check(D.inner === 6, 1);
  check(D.early.every((threw) => threw), 2);
  check(log === "left", 3);
  check(D.t === 10, 4);
  check(readT() === 10 && callM() === 2 && make() === 3, 5);
  check(put() === 7, 6);
  bump();
  check(D.t === 8 && test() === false && new D() instanceof D, 7);
  return failed;
}
