// A loop junction of `number` to which a path brings `0`: part of it by the
// subtype relation, which the walk's own subset test would miss (from
// INT-027's fuzz, profile `locals`).
// (The other side of a test of row `loop-incomplete-narrowing`'s
// detector, which PRF-026 removed: since then a read in or after a loop
// has a finished analysis's type in `submilli` mode, O-130.)
enum E {
  A = 1,
  B,
}
function f(a: number | null, b: string | undefined, c: string | number): string {
  let acc = "";
  let x: string | number = "q";
  let y: string | number = 3;
  let i0 = 0;
  while (i0 < 3) {
    i0 = i0 + 1;
    if (!(y !== 0)) {
      continue;
    }
    if (!x) {
      y = (y ?? "q");
    }
    acc = acc.concat(String((x || (x && a))), ",");
  }
  return acc;
}
function main(): string {
  return f(7, "", 0).concat("|", f(null, "s", 3), "|", f(null, undefined, "q"), "|", f(null, "s", 0));
}
