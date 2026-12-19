// result: 0
// A member of an intersection's built-in part is read and called through
// the part's view, and its element by index too (INT-031, D-248, D-262).
const L = "length";
function len(x: string[] & { extra?: number }): number { return x.length + x["length"] + x[L]; }
function push(x: number[] & { extra?: number }): number { x.push(7); return x.indexOf(7); }
function at(x: number[] & { extra?: number }, i: number): number { return x[i]; }
function put(x: number[] & { extra?: number }, i: number): void { x[i] = 5; }
function either(x: (number[] & { extra?: number }) | string): number { return x.length; }
function main(): number {
  // (PRF-020, D-933) declared at the intersections: an array value lacks
  // the optional member it would be held at.
  const words: string[] & { extra?: number } = ["a", "b"];
  if (len(words) !== 6) return 1;
  const xs: number[] & { extra?: number } = [1];
  if (push(xs) !== 1) return 2;
  put(xs, 0);
  if (at(xs, 0) !== 5 || at(xs, 1) !== 7) return 3;
  if (either(xs) !== 2 || either("abc") !== 3) return 4;
  return 0;
}
