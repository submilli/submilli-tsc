// result: none none undefined undefined 9 9 none 3 7 | 20 20 20 20 2 2 20 20 20
// An assignment's own value used beyond a check, a template literal type, a
// shorthand member's default in an assignment pattern (I-730), each of a stored
// read (I-724).
let G: number | undefined = 1;
let H: number | undefined = 1;
let K: number | undefined = 1;
const xs: number[] = [10, 20];
function show(v: unknown): string {
  return v === undefined ? "none" : String(v);
}
function kept(x: `${number | undefined}`): number {
  return x.length;
}
function values(i: number): string {
  G = xs[i];
  const chained = show((H = G));
  const twice = show((K = H = G));
  const c = `${G}` as const;
  const t: `${number | undefined}` = `${G}`;
  return [chained, twice, c, t, kept(`${G}`), c.length, show(K)].join(" ");
}
function shorthand(i: number, o: { G?: number }): number {
  H = xs[i];
  ({ G = H } = o);
  return G ?? 3;
}
function pattern(i: number): number {
  G = xs[i];
  ({ v: H } = { v: G });
  return H ?? 7;
}
function main(): string {
  return [5, 1].map((i) => [values(i), shorthand(i, {}), pattern(i)].join(" ")).join(" | ");
}
