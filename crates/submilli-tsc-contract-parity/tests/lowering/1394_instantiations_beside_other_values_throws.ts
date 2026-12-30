// throws: Error: boom 4
// console: n5
// console: 2
// A failing run through INT-101's instantiation expressions: a value of a
// union that is no function kept as it is, a `void` one that holds a
// number, then the function instantiated, which throws.
function id<T>(x: T): T {
  return x;
}
type Or<T> = typeof id | T;
function beside<F extends Or<number>>(h: F): string {
  const k = h<number>;
  return typeof k === "number" ? "n" + String(k) : "f" + String(k(4));
}
function ofVoid<F extends Or<void>>(h: F): number {
  if (h) {
    const k = h<number>;
    return typeof k === "function" ? k(3) : 2;
  }
  return 0;
}
function five(): number {
  return 5;
}
function boom<T>(x: T): T {
  throw new Error("boom " + String(x));
}
function main(): string {
  const hidden: () => void = five;
  console.log(beside(5));
  console.log(String(ofVoid(hidden())));
  return beside(boom);
}
