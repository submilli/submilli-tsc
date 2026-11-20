// A generic function held at a plain function type of arrays, which the
// relation reads instantiated there (`(x: string) => string[]`, INT-038):
// its arrays are of the place's elements (the other side of
// `array-invariance`).
function wrap<T>(x: T): T[] {
  return [x];
}
function first<T>(xs: T[]): T {
  return xs[0];
}
function main(): number {
  const shared: string[] = ["a"];
  const g: (x: string) => string[] = wrap;
  const h: (xs: string[]) => string = first;
  return g("b").length + h(shared).length;
}
