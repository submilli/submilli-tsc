// result: 1|1|6
// An array literal of a generic and a plain function held at an array of
// a union of their types (INT-050, as I-247's conditional): each element
// as it is.
function g<T>(s: readonly string[], x: T): T {
  return x;
}
function h(s: readonly string[], x: number): number {
  return x + 1;
}
function main(): string {
  const c: boolean = true;
  const a: (typeof g | typeof h)[] = [g, h];
  const b: (typeof g | typeof h)[] = [c ? g : h, h];
  const second = a[1];
  return (a[0] === g ? 1 : 0) + "|" + (b[0] === g ? 1 : 0) + "|" + (second === h ? h([], 5) : 0);
}
