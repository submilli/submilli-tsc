// result: none none 3 4 5 6 | 20 20 20 20 20 20
// A stored read assigned to a variable TypeScript types by its assignments (a
// module-level `let v;`, one of `undefined`, a function's own, a `case` clause's),
// to a `for…of` head's variable, and held by a local where TypeScript narrows it
// to `never` (I-724).
let G: number | undefined = 1;
let bare;
let none = undefined;
const xs: number[] = [10, 20];
function show(v: unknown): string {
  return v === undefined ? "none" : String(v);
}
function clause(k: number): number {
  switch (k) {
    case 0:
      let v;
      v = G;
      return v ?? 3;
    case 1:
      v = 2;
      return v;
  }
  return 0;
}
function head(us: (number | undefined)[]): number {
  for (let v of us) {
    v = G;
    return v ?? 4;
  }
  return 0;
}
function own(): number {
  let v = undefined;
  v = G;
  return v ?? 5;
}
function never(): number {
  if (G === undefined) {
    const v = G;
    return v ?? 6;
  }
  return G;
}
function all(i: number): string {
  G = xs[i];
  bare = G;
  none = G;
  const shown = [show(bare), show(none)];
  G = xs[i];
  const c = clauseOf(i);
  const h = headOf(i);
  const o = ownOf(i);
  return [...shown, c, h, o, neverOf(i)].join(" ");
}
function clauseOf(i: number): number {
  G = xs[i];
  return clause(0);
}
function headOf(i: number): number {
  G = xs[i];
  return head([1]);
}
function ownOf(i: number): number {
  G = xs[i];
  return own();
}
function neverOf(i: number): number {
  G = xs[i];
  return never();
}
function main(): string {
  return all(5) + " | " + all(1);
}
