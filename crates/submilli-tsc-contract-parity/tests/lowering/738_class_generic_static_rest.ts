// result: 0
// A generic static method's call with a rest parameter (INT-074, I-411):
// its arguments packed into an array of its declared slots, as a generic
// function's are: of an array, a tuple, a union of tuples, after a fixed
// parameter, with a spread, arguments of no one member, and a spread of a
// union's value.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class K {
  static s<U>(...xs: U[]): number {
    return xs.length;
  }
  static t<U>(...xs: [U, U]): U {
    return xs[1];
  }
  static u<U>(...xs: [U] | [U, U]): number {
    return xs.length;
  }
  static f<U>(a: string, ...xs: U[]): number {
    return a.length * 10 + xs.length;
  }
  static e<U>(...xs: U[]): U[] {
    return xs;
  }
  static g<T>(...xs: ["a", T] | ["b", T]): string {
    return xs[0];
  }
  static h<T>(...xs: [T] | [string, string]): number {
    return xs.length;
  }
}
function main(): number {
  const ys = [1, 2];
  const k: "a" | "b" = ys.length > 1 ? "b" : "a";
  const v: [number] | [string, string] = ys.length > 1 ? ["p", "q"] : [1];
  check(K.s(1, 2, 3) === 3 && K.s() === 0, 1);
  check(K.t("x", "y") === "y", 2);
  check(K.u(1) === 1 && K.u(1, 2) === 2, 3);
  check(K.f("ab", 1) === 21 && K.f("a") === 10, 4);
  check(K.e(...ys, 3).length === 3 && K.e<string>().length === 0, 5);
  check(K.g(k, 2) === "b", 6);
  check(K.h(...v) === 2, 7);
  return failed;
}
