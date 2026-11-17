// result: 0
// An element of an array, a tuple or a string by a key of a string type
// whose values are numbers' names (`${number}`, a union of such names, a
// number beside them) is the element its number names, read and written
// (INT-031, D-262).
function at(xs: number[], k: `${number}`): number { return xs[k]; }
function put(xs: number[], k: `${number}`, v: number): void { xs[k] = v; }
function char(s: string, k: "0" | "1"): string { return s[k]; }
function slot(t: [number, string], k: "0" | "1"): number | string { return t[k]; }
function mixed(xs: number[], k: 0 | "1"): number { return xs[k]; }
function main(): number {
  const xs = [4, 5];
  if (at(xs, "1") !== 5 || at(xs, "0") !== 4) return 1;
  put(xs, "1", 9);
  if (xs[1] !== 9) return 2;
  if (char("ab", "1") !== "b") return 3;
  if (slot([4, "x"], "1") !== "x" || slot([4, "x"], "0") !== 4) return 4;
  if (mixed(xs, "1") !== 9 || mixed(xs, 0) !== 4) return 5;
  return 0;
}
