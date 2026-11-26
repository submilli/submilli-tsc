// throws: TypeError: 2
// A failing run through a rest parameter of a union of tuples (INT-072,
// D-456).
function f(...xs: [number] | [string, string]): number { return xs.length; }
function main(): number {
  throw new TypeError(String(f("a", "b")));
}
