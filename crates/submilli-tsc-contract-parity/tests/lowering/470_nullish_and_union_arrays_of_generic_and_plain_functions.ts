// result: 0|1|1|1
// A `??` of a generic and a plain function at a union of their types,
// returned and passed, and an array literal of them at a union with an
// array of them, and with a spread (I-247's kind, INT-050): each value as
// it is.
function g<T>(s: readonly string[], x: T): T {
  return x;
}
function h(s: readonly string[], x: number): number {
  return x + 1;
}
function pick(m: typeof g | undefined): typeof g | typeof h {
  return m ?? h;
}
function isG(f: typeof g | typeof h): number {
  return f === g ? 1 : 0;
}
function main(): string {
  const m: typeof g | undefined = g;
  const v: (typeof g | typeof h)[] | number = [g, h];
  const first = typeof v === "number" ? 0 : v[0] === g ? 1 : 0;
  const base: (typeof g | typeof h)[] = [h];
  const spread: (typeof g | typeof h)[] = [...base, g];
  return [pick(undefined) === g ? 1 : 0, isG(m ?? h), first, spread[1] === g ? 1 : 0].join("|");
}
