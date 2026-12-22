// A loop whose junction is a `number` and a path brings `0`: part of it by
// the subtype relation (the walk's own subset test would tell them apart).
// (The other side of a test of row `loop-incomplete-narrowing`'s
// detector, which PRF-026 removed: since then a read in or after a loop
// has a finished analysis's type in `submilli` mode, O-130.)
function f(): string {
  let x: number | boolean = true;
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
