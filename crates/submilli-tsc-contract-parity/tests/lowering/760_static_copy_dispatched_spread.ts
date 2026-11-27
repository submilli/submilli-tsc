// result: 0
// Dispatched calls in a static member that a subclass runs its own copy
// of (INT-085, D-507, I-424): each copy holds the call's arguments under
// the names of its member's own function, which the call's authored list
// (kept under the span the copies share) reads; a spread into fixed
// parameters, into a rest parameter, and arguments left out.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
const pair: [string, number] = ["b", 0];
const nums: number[] = [1, 2, 3];
class A {
  m(...xs: number[]): number {
    return xs.length;
  }
  n(x: number, y?: number): number {
    return x + (y ?? 0);
  }
}
class B {
  m(...xs: number[]): number {
    return xs.length * 10;
  }
  n(x: number, y?: number): number {
    return x * 10 + (y ?? 0);
  }
}
class P {
  static tag: string = "p";
  static find(x: string | string[]): number {
    return this.tag.length + x.indexOf(...pair);
  }
  static rest(u: A | B): number {
    return this.tag.length + u.m(...nums) + u.m(4, ...nums);
  }
  static left(u: A | B): number {
    return this.tag.length + u.n(1) + u.n(2, 3);
  }
  static get g(): number {
    const x: string | string[] = this.tag.length > 1 ? ["a", "b"] : "abc";
    return this.tag.length + x.indexOf(...pair);
  }
}
class Q extends P {}
class R extends Q {
  static tag: string = "rrr";
}
function main(): number {
  check(P.find("abc") === 2 && Q.find(["a", "b"]) === 2 && R.find("zzb") === 5, 1);
  check(P.rest(new A()) === 8 && R.rest(new B()) === 73, 2);
  check(P.left(new A()) === 7 && Q.left(new B()) === 34, 3);
  check(P.g === 2 && R.g === 4, 4);
  return failed;
}
