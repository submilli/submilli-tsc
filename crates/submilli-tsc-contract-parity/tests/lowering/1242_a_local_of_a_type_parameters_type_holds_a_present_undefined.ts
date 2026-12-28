// result: 0
// A local of a type parameter's type that holds a value which may be a read
// that finds none, of an instance `number | undefined`: where the value is
// there and is `undefined`, a use at `T` gives it, as JavaScript does. The
// value is a chain's, a conditional's, a `??`'s, a comma's or an assignment's.
// So is a chain's `undefined` for an absent optional member read by a generic
// key, a chain assigned where the assignment's value is used, and a `switch`
// on such a local by a label that is no literal.
// The pinned back end sets the local's present flag from the value but for a
// read's own, so it takes the `undefined` as missing and throws (SUB-2873).
let failures = 0;
function check(give: () => unknown, what: string): void {
  try {
    if (give() === undefined) {
      return;
    }
  } catch (e) {}
  console.log(what);
  failures++;
}
type V<T> = { v: T };
type N = number | undefined;
function read<T>(xs: T[]): T {
  const h = xs[0];
  return h;
}
function chain<T>(vs: V<T>[]): T {
  const h = vs[0]?.v;
  return h;
}
function assigned<T>(vs: V<T>[]): T {
  let h = vs[1]?.v;
  h = vs[0]?.v;
  return h;
}
function branch<T>(xs: T[], c: boolean): T {
  const h = c ? xs[0] : xs[1];
  return h;
}
function coalesced<T>(xs: T[], n: null): T {
  const h = n ?? xs[0];
  return h;
}
function comma<T>(xs: T[]): T {
  let n = 0;
  const h = (n++, xs[0]);
  return h;
}
function stored<T>(xs: T[]): T {
  let h = xs[1];
  const g = (h = xs[0]);
  return g;
}
interface P {
  a: number;
  b?: string;
}
function annotated<T>(vs: V<T>[]): T {
  const h: T | undefined = vs[0]?.v;
  return h;
}
function keyed<K extends keyof P>(ps: P[], k: K): P[K] {
  const h = ps[0]?.[k];
  return h;
}
function written<T>(o: V<T>, vs: V<T>[]): T {
  return (o.v = vs[0]?.v);
}
function switched<T>(vs: V<T>[], d: T): string | undefined {
  const h = vs[0]?.v;
  switch (h) {
    case d:
      return "d";
    case undefined:
      return undefined;
    default:
      return "x";
  }
}
function main(): number {
  const xs: N[] = [undefined, 2];
  const vs: V<N>[] = [{ v: undefined }, { v: 2 }];
  check(() => read<N>(xs), "a read");
  check(() => chain<N>(vs), "a chain");
  check(() => assigned<N>(vs), "an assigned chain");
  check(() => branch<N>(xs, true), "a conditional");
  check(() => coalesced<N>(xs, null), "a `??`");
  check(() => comma<N>(xs), "a comma");
  check(() => stored<N>(xs), "an assignment's value");
  check(() => annotated<N>(vs), "an annotated local");
  check(() => keyed([{ a: 1 }], "b"), "an absent member by a generic key");
  check(() => written<N>({ v: 1 }, vs), "a member's assignment as a value");
  check(() => switched<N>(vs, 5), "a `switch`");
  return failures;
}
