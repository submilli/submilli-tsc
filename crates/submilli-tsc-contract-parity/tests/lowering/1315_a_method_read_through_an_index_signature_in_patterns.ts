// result: 8 2 TypeError TypeError TypeError 9 / 8 TypeError TypeError / 8 TypeError / 8 TypeError / 8 TypeError / a TypeError TypeError / function TypeError
// An element of an array's intersection with an index signature, by a key of
// no literals, that is one of the array's own methods: the signature types it
// `number` and JavaScript gives the function. The read of a value that the
// signature's type excludes throws a `TypeError` (row
// `index-signature-method-read`, O-378), in every form of a pattern.
type Numbers = { [k: string]: number };
type X = number[] & Numbers;
type Names = string[] & { [k: string]: string };
type Actions = (() => string)[] & { [k: string]: () => string };
function shown(read: () => unknown): string {
  try {
    const value = read();
    return typeof value === "function" ? "function" : String(value);
  } catch (error) {
    return error instanceof TypeError ? "TypeError" : "another";
  }
}
function declared(x: X, k: string): number {
  const { [k]: v = 9 } = x;
  return v;
}
function assigned(x: X, k: string): number | undefined {
  let v: number | undefined;
  ({ [k]: v } = x);
  return v;
}
function parameter({ [key()]: v }: X): number | undefined {
  return v;
}
let k = "1";
function key(): string {
  return k;
}
function looped(xs: X[], k: string): number | undefined {
  for (const { [k]: v } of xs) {
    return v;
  }
  return undefined;
}
function nested(o: { x: X }, k: string): number | undefined {
  const {
    x: { [k]: v },
  } = o;
  return v;
}
function name(x: Names, k: string): string | undefined {
  const { [k]: v } = x;
  return v;
}
// (A method is a function, but not of the type the signature has.)
function action(x: Actions, k: string): unknown {
  const { [k]: v } = x;
  return v;
}
function main(): string {
  const none: Numbers = {};
  const x: X = Object.assign([7, 8], none);
  const noNames: { [k: string]: string } = {};
  const names: Names = Object.assign(["a"], noNames);
  const ones: (() => string)[] = [() => "a"];
  const noActions: { [k: string]: () => string } = {};
  const actions: Actions = Object.assign(ones, noActions);
  const of = (keys: string[], read: (k: string) => unknown): string =>
    keys.map((k) => shown(() => read(k))).join(" ");
  return [
    of(["1", "length", "push", "toString", "map", "zz"], (k) => declared(x, k)),
    of(["1", "push", "at"], (k) => assigned(x, k)),
    of(["1", "push"], (to) => {
      k = to;
      return parameter(x);
    }),
    of(["1", "push"], (k) => looped([x], k)),
    of(["1", "push"], (k) => nested({ x }, k)),
    of(["0", "push", "length"], (k) => name(names, k)),
    of(["0", "length"], (k) => action(actions, k)),
  ].join(" / ");
}
