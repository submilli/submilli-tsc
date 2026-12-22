// A `??` in a branch of `? :` (no condition), reached from the loop's head
// through the back edge: it narrows nothing, as only a condition does.
// (The other side of a test of row `coalesce-condition-narrowing`'s
// detector, which PRF-026 removed: since then a `??` in a condition
// narrows nothing in `submilli` mode, O-128.)
function f(c: boolean): string {
  let a: 0 | 1 | null = 1;
  let acc = "";
  let i = 0;
  while (i < 2) {
    i = i + 1;
    acc = acc.concat(String(a), ",");
    a = 0;
    const v = c ? (a ?? 1) : 0;
    acc = acc.concat(String(v), ",");
  }
  return acc;
}
function main(): string {
  return f(true).concat(f(false));
}
