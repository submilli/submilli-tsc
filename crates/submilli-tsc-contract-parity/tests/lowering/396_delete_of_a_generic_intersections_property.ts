// result: 0
// `delete` of an optional property that a generic intersection's type
// parameter declares through its bound (INT-035's review, round 2): the
// receiver is the value as it is, by a property access, a held key, and
// on either side of the intersection.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
type A = { a?: number };
function left<T extends A>(o: T & { b?: number }): boolean {
  return delete o.a;
}
function right<T extends A>(o: { c: 1 } & T): boolean {
  return delete o.a;
}
function held<T extends A>(o: T & { c: 1 }): boolean {
  const k = "a";
  return delete o[k];
}
function has(o: A): boolean {
  return "a" in o;
}
function main(): number {
  // (PRF-020, D-933) declared with optional members: a literal's widened
  // type, whose `a` and `b` are required, no longer holds at optional ones.
  const x: { a?: number; b?: number } = { a: 1, b: 2 };
  check(left(x) && !has(x) && x.b === 2, 1);
  const y: { a?: number; c: 1 } = { a: 1, c: 1 };
  check(right(y) && !has(y), 2);
  const z: { a?: number; c: 1 } = { a: 1, c: 1 };
  check(held(z) && !has(z), 3);
  return failed;
}
