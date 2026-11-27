// throws: TypeError: i3
// A failing run in a generic function value converted to the one instance
// it is at each member of a union it fits (INT-083, I-412, D-485): the
// callee calls it through the union, and it throws.
const thrower = <T,>(x: T): T => { throw new TypeError("i" + String(x)); };
function h(f: ((x: number) => number) | ((x: number) => number | string)): string { return String(f(3)); }
function main(): string {
  return h(thrower);
}
