// throws: TypeError: 2
// A failing run after a member called through a cast (INT-073, I-340).
class C {
  static s = 2;
  static m(): number { return this.s; }
}
function main(): number {
  throw new TypeError(String((C.m as () => unknown)()));
}
