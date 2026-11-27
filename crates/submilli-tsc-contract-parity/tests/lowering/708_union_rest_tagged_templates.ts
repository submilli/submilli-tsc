// result: 0
// A tagged template whose tag's rest parameter, of a union, starts at the
// first position (INT-081, I-250, D-479): the template object is the
// first packed argument, of the contract's `readonly string[]`; with a
// substitution of a discriminated union, the arguments' tuple viewed as
// the union.
function tag(...xs: [readonly string[]] | [readonly string[], number]): number { return xs.length; }
function d(...xs: [readonly string[], "a"] | [readonly string[], "b"]): string { return xs[0].join("|") + xs[1]; }
function main(): number {
  if (tag`a${1}b` !== 2) return 1;
  if (tag`plain` !== 1) return 2;
  const k: "a" | "b" = Math.random() > 2 ? "a" : "b";
  if (d`x${k}y` !== "x|yb") return 3;
  return 0;
}
