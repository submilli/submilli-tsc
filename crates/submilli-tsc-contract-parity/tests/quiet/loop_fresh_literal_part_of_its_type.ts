// A loop junction of `string | true` to which a path brings `true` (a fresh
// and a regular literal): part of it by the subtype relation, which the
// walk's own subset test would miss (from INT-027's fuzz, profile `locals`).
// (The other side of a test of row `loop-incomplete-narrowing`'s
// detector, which PRF-026 removed: since then a read in or after a loop
// has a finished analysis's type in `submilli` mode, O-130.)
enum E {
  A = 1,
  B,
}
function f(a: string, b: number, c: 0 | 1): string {
  let acc = "";
  let x: boolean | string = true;
  let y: boolean | string = true;
  x = "";
  let i0 = 0;
  while (i0 < 3) {
    i0 = i0 + 1;
    if (typeof x !== "undefined") {
      acc = acc.concat(String(y!), ",");
      y = (x ?? false);
    } else {
      if (x !== true) {
        acc = acc.concat(String(y), ",");
        let i1 = 0;
        while (i1 < 3) {
          i1 = i1 + 1;
          acc = acc.concat(String(y!), ",");
          if (typeof a === "string") {
            acc = acc.concat(String(a.length), ",");
          }
        }
      }
      if (x) {
        x = x;
      }
      x = y;
    }
  }
  return acc;
}
function main(): string {
  return f("a", -3, 1).concat("|", f("0", -3, 0), "|", f("0", -3, 1), "|", f("0", -3, 0), "|", f("0", 5, 0));
}
