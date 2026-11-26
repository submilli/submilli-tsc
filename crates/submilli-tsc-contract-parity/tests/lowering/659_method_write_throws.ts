// throws: Error: replaced 2
// console: 1
// A failing run through a method written (INT-070, CD-022 (2)): the
// instance's own property replaces the prototype's method, and the base's
// own call finds it and throws.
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
  c.step = (): number => {
    throw new Error("replaced " + String(c.n + 1));
  };
  return c.run();
}
