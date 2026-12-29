// throws: Error: replaced 2
// console: 1
// A failing run through a method replaced (INT-070, CD-022 (2)): the
// instance's own property replaces the prototype's method, and the base's
// own call finds it and throws. (PRF-024, D-949) method-slot-write: an
// assignment of the method is rejected since; `Object.assign` writes the
// instance's own property alike.
// (PRF-158) method-write-by-call: the source is held as an `object`,
// whose type names no method.
class Counter {
  n = 0;
  step(): number {
    this.n = this.n + 1;
    return this.n;
  }
  run(): number {
    return this.step();
  }
}
function main(): number {
  const c = new Counter();
  console.log(String(c.run()));
  Object.assign(c, {
    step: (): number => {
      throw new Error("replaced " + String(c.n + 1));
    },
  } as object);
  return c.run();
}
