// A loop whose junction's type holds what each path brings, a literal of a
// union with literals: a fixed point.
// (The other side of a test of row `loop-incomplete-narrowing`'s
// detector, which PRF-026 removed: since then a read in or after a loop
// has a finished analysis's type in `submilli` mode, O-130.)
function f(): string {
  let x: 0 | 1 | boolean = true;
  let acc = "";
  let i = 0;
  while (i < 2) {
    i = i + 1;
    if (typeof x === "number") {
      acc = acc.concat(String(x + 1));
    }
    x = 0;
  }
  return acc;
}
function main(): string {
  return f();
}
