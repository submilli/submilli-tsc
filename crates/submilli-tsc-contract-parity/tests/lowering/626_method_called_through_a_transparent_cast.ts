// result: 1,2,4,3|6|b|3|2
// A method called through a `satisfies` or a cast to its own type (I-309,
// INT-054): the call's callee is the member the operand names, as in
// parentheses, so JavaScript's `this` is the receiver: the array grows,
// the class's method reads its instance, the string's method its string;
// a namespace's function too; a class's static method runs on its class.
class C { v = 5; m(i: number): number { return this.v + i; } }
class S {
  static s = 2;
  static m(): number {
    return this.s;
  }
}
function main(): string {
  const xs = [1, 2];
  (xs.push satisfies unknown)(4);
  (xs.push as typeof xs.push)(3);
  const c = new C();
  const r = (c.m satisfies (i: number) => number)(1);
  const str = "abc";
  const s = (str.charAt as typeof str.charAt)(1);
  return xs.join(",") + "|" + r + "|" + s + "|" + (Math.max satisfies unknown)(2, 3) + "|" + (S.m satisfies () => number)();
}
