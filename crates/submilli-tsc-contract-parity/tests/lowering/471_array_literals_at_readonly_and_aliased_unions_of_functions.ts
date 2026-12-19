// result: 2|2|2|2|2|1|2
// Array literals of a generic and a plain function at a readonly, an
// aliased and a union contextual type of an array of their union
// (INT-050's review, round 2): the literal is the array JavaScript makes,
// held there as it is; and a call of an object's field of a generic
// intersection's type through its constraint.
function g<T>(s: readonly string[], x: T): T {
  return x;
}
function h(s: readonly string[], x: number): number {
  return x + 1;
}
type GH = typeof g | typeof h;
type L = GH[];
function len(xs: readonly GH[]): number {
  return xs.length;
}
function make(): readonly GH[] {
  return [g, h];
}
function field<F extends (x: number) => number>(o: { m: F & { tag?: 1 } }): number {
  return o.m(1);
}
function main(): string {
  const c: boolean = true;
  // (PRF-020, D-933) the field's arrow is declared at the tagged type: an
  // arrow nested in an object literal lacks the optional member `tag`.
  const double: ((x: number) => number) & { tag?: 1 } = (x: number): number => x * 2;
  const a: readonly GH[] = [g, h];
  const b: L = [g, h];
  const r: ReadonlyArray<GH> = [h, g];
  const t: readonly [GH, number] = [c ? g : h, 1];
  return [
    a.length,
    b.length,
    r.length,
    len([g, h]),
    make().length,
    t[0] === g ? 1 : 0,
    field({ m: double }),
  ].join("|");
}
