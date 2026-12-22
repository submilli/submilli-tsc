// A read after a `??` condition that a later `typeof` test governs.
// (The other side of a test of row `coalesce-condition-narrowing`'s
// detector, which PRF-026 removed: since then a `??` in a condition
// narrows nothing in `submilli` mode, O-128.)
function f(x: number | null): string {
  let acc = "";
  if (x ?? false) {
    acc = "c";
  }
  if (typeof x === "number") {
    return acc.concat(String(x + 1));
  }
  return acc.concat("n");
}
function main(): string {
  return f(0).concat(f(null), f(3));
}
