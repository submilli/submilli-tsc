// result: 1|1|0|1|0|hi
// A conditional of a generic and a plain function held at a union of
// their types (I-247, INT-050): the function the condition takes, as it
// is, where no reference the checker narrows by it takes it: returned
// from a function of a written return type, passed, held in an array
// literal, nested.
function g<T>(s: readonly string[], x: T): T {
  return x;
}
function h(s: readonly string[], x: number): number {
  return x + 1;
}
function k(s: readonly string[], x: number): number {
  return x + 2;
}
function pick(c: boolean): typeof g | typeof h {
  return c ? g : h;
}
function isG(f: typeof g | typeof h | typeof k): number {
  return f === g ? 1 : 0;
}
function greet(f: typeof g | typeof h): string {
  return f === g ? g([], "hi") : "no";
}
function main(): string {
  const c: boolean = true;
  const d: boolean = false;
  const a: (typeof g | typeof h)[] = [c ? g : h];
  return [
    isG(pick(true)),
    isG(c ? g : h),
    isG(!c ? g : h),
    a[0] === g ? 1 : 0,
    isG(d ? g : d ? h : k),
    greet(c ? g : h),
  ].join("|");
}
