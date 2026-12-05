// result: 2|1|1|A
// A function of a rest parameter held at a function type of as many fixed
// parameters (row `rest-function-at-as-many-parameters`, SUB-2432, I-228:
// the back end threw or took a string as the rest array until `465e9495`,
// INT-091's re-pin): JavaScript passes the arguments into the rest
// parameter, of a script's function, of a closure of a tuple's rest, and of
// a function of the global scope read as a value.
function k(a: number, ...r: number[]): number {
  return a + r.length;
}
function logAll(...xs: unknown[]): number {
  return xs.length;
}
function main(): string {
  const f: (a: number, b: number) => number = k;
  const g: (s: string) => number = logAll;
  const t = (...args: [number, string?]): number => args.length;
  const h: (a: number) => number = t;
  const fc: (n: number) => string = String.fromCodePoint;
  return [f(1, 2), g("two"), h(5), fc(65)].join("|");
}
