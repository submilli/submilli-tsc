// result: 6|21
// A call of a value of `NonNullable<F>` (`g!`) and of `F & { tag?: 1 }`,
// `F` bounded by a function type (I-213, INT-050): through the base
// constraint, as TypeScript calls it.
function nonNull<F extends ((x: number) => number) | undefined>(g: F): number {
  return g!(3);
}
function tagged<F extends (x: number) => number>(g: F & { tag?: 1 }): number {
  return g(1);
}
function main(): string {
  return nonNull((x: number): number => x * 2) + "|" + tagged((x: number): number => x * 21);
}
