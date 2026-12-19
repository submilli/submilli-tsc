// result: 2|1|3|1|z|2|x
// A rest of a union with variadic members (INT-091, CD-032): a spread of
// a union of tuples, viewed as the union; arguments past the fixed
// elements, which only a variadic member fits; and a pattern's default
// inside a variadic tuple's prefix (the element is there) and past it (it
// may miss, as an array's).
function tagged<U extends unknown[]>(...args: ["a", ...U] | ["b", number]): number { return args.length; }
function t2<U extends unknown[]>(...args: ["a", ...U] | ["b", ...U]): number { return args.length; }
function pick(): "a" | "b" { return "b"; }
function spread(v: ["a", 1] | ["b", 2]): number { return tagged(...v); }
// (PRF-020, D-933) readonly constraints: `inside` and `past` are instantiated
// with tuples, which a mutable array constraint rejects (`array-invariance`).
function inside<U extends readonly string[]>(t: [number, ...U]): number { const [a = 9] = t; return a; }
function past<U extends readonly string[]>(t: [number, ...U]): string { const [, b = "z"] = t; return b; }
function main(): string {
  const k = pick();
  return [
    spread(["b", 2]), tagged("a"), t2(k, 1, 2), inside<[]>([1]), past<[]>([1]),
    tagged("a", 1), past<["x"]>([0, "x"]),
  ].join("|");
}
