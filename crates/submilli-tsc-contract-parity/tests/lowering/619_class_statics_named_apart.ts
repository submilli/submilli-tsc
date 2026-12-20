// result: 0
// INT-067 (D-428): the statics the lowering writes for a class keep apart
// from the statics a class names so: a static method beside a static
// `"sm#<held>"` (a write of it, which held it, is a method's, rejected
// since: PRF-024, D-949, row `method-slot-write`); a subclass's own property, beside statics
// `"s#<own>"`, `"s#<own>#<get>"` and `"s#<present>"`; a static field
// written through `this` of a subclass's static method (the subclass's
// own property), and a static accessor's setter called through `this` of
// a static method that a subclass runs.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class C {
  static "sm#<held>"(): number {
    return 7;
  }
  static sm(): number {
    return 1;
  }
  static "s#<own>#<get>"(): number {
    return 8;
  }
}
class B {
  static s: number = 1;
  static v: number = 0;
  static "s#<own>"(): number {
    return 3;
  }
  static set p(x: number) {
    B.v = x;
  }
  static get p(): number {
    return B.v;
  }
  static m(): void {
    this.p = 5;
  }
}
class D extends B {
  static "s#<own>#<get>"(): number {
    return 4;
  }
  static "s#<present>"(): number {
    return 5;
  }
  static f(): void {
    this.s = 9;
  }
}
function main(): number {
  check(C.sm() === 1 && C["sm#<held>"]() === 7 && C["s#<own>#<get>"]() === 8, 1);
  check(B["s#<own>"]() === 3 && D["s#<own>#<get>"]() === 4 && D["s#<present>"]() === 5, 2);
  check(D.s === 1, 3);
  D.f();
  check(B.s === 1 && D.s === 9, 4);
  D.m();
  check(B.v === 5 && D.p === 5, 5);
  return failed;
}
