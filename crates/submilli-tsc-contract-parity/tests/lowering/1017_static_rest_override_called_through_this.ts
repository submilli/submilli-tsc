// result: 0
// A static method a subclass redeclares with a rest parameter over the
// base's fixed ones, called through `this` of a base's static member run
// on the subclass (PRF-018, row `rest-and-overrides`, O-35: an override
// of a rest parameter declares every parameter of the one it overrides):
// the call binds its arguments by the base's parameters, and JavaScript
// gives the subclass's method its arguments one by one, its rest the ones
// after its fixed parameters. Refused by the static copies before.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class B {
  static k(x: number, y: number): number {
    return x + y;
  }
  static run(): number {
    return this.k(3, 4);
  }
}
class D extends B {
  static k(...xs: number[]): number {
    return xs.length * 100 + xs[0] * 10 + xs[1];
  }
}
class E extends B {
  static k(x: number, ...ys: number[]): number {
    return x * 10 + ys.length;
  }
}
function main(): number {
  check(B.run() === 7, 1);
  check(D.run() === 234, 2);
  check(E.run() === 31, 3);
  return failed;
}
