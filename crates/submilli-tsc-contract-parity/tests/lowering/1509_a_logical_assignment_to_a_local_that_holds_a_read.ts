// result: 0
// A logical assignment to a local that holds a read which may find no value
// (D-2189): the local is missing afterwards where the operand that gives its
// value is, so a use at `T` throws and a check sees `undefined`, and its
// `undefined` is the value where that operand is there. `h &&= v` of a missing
// `h` leaves it missing, as `h = h && v` does. So it is where the assignment
// is used as a value, and where the local is annotated with `undefined`.
let failures = 0;
function expect(what: string, give: () => unknown, wanted: string): void {
  let got = "";
  try {
    got = String(give());
  } catch (e) {
    got = e instanceof Error && e.message.includes("found no value") ? "missing" : `error ${String(e)}`;
  }
  if (got !== wanted) {
    console.log(`${what}: ${got}, not ${wanted}`);
    failures++;
  }
}
type N = number | undefined;
function nullish<T>(xs: T[], ys: T[]): T {
  let h = xs[0];
  h ??= ys[0];
  return h;
}
function or<T>(xs: T[], ys: T[]): T {
  let h = xs[0];
  h ||= ys[0];
  return h;
}
function and<T>(xs: T[], ys: T[]): T {
  let h = xs[0];
  h &&= ys[0];
  return h;
}
function andValue<T>(xs: T[], v: T): T {
  let h = xs[0];
  h &&= v;
  return h;
}
function checked<T>(xs: T[], v: T): string {
  let h = xs[0];
  h &&= v;
  return h === undefined ? "none" : "some";
}
class Box<T> {
  constructor(private readonly items: Map<string, T>) {}
  first(a: string, b: string): T {
    let h = this.items.get(a);
    h ??= this.items.get(b);
    return h ?? this.only(b);
  }
  only(a: string): T {
    const r: Record<string, T> = {};
    let h = r[a];
    h ||= r["z"];
    return h;
  }
}
function annotated<T>(r: Record<string, T>, v: T, on: boolean): T {
  let g: T | undefined = r.q;
  on && (g &&= v);
  return g;
}
function tested<T>(r: Record<string, T>, v: T): T {
  let h = r.q;
  h &&= v;
  let g: T | undefined = r.q;
  if ((g &&= v)) {
    return g;
  }
  return h ?? g;
}
function nested<T>(r: Record<string, T>, v: T): T {
  let h: T | undefined = r.q;
  let g: T | undefined = r.p;
  g = h &&= v;
  return g === undefined ? h : v;
}
// (A chain's own value is no logical assignment's, whatever its key.)
function keyed<K extends "tag">(x: (string[] & { tag: string }) | undefined, k: K): string {
  let h = x?.[k];
  return "" + h;
}
function trimmed(xs: string[]): string {
  let h = xs[0];
  h &&= h.trim();
  return h ?? "none";
}
function plain(xs: number[]): number {
  let h = xs[0];
  h &&= 5;
  return h;
}
function main(): number {
  const none: N[] = [];
  const there: N[] = [undefined];
  expect("`??=`, both missing", () => nullish<number>([], []), "missing");
  expect("`??=`, the right missing", () => nullish<N>(there, none), "missing");
  expect("`??=`, the right there", () => nullish<N>(none, there), "undefined");
  expect("`??=`, kept", () => nullish<N>([0], none), "0");
  expect("`||=`, both missing", () => or<number>([], []), "missing");
  expect("`||=`, the right missing", () => or<N>([0], none), "missing");
  expect("`||=`, the right there", () => or<N>([0], there), "undefined");
  expect("`&&=`, the right missing", () => and<number>([1], []), "missing");
  expect("`&&=`, the right there", () => and<N>([1], there), "undefined");
  expect("`&&=`, the left there", () => and<N>(there, none), "undefined");
  expect("`&&=`, the left missing", () => and<N>(none, there), "missing");
  expect("`&&=` of a value, the left missing", () => andValue<number>([], 1), "missing");
  expect("`&&=` of a value, the left there", () => andValue<N>(there, 1), "undefined");
  expect("a check, the left missing", () => checked<number>([], 1), "none");
  expect("a check, the value", () => checked<number>([2], 1), "some");
  expect("a class's", () => new Box<number>(new Map([["b", 3]])).first("a", "b"), "3");
  expect("a class's, missing", () => new Box<number>(new Map()).first("a", "b"), "missing");
  expect("annotated, a value, missing", () => annotated<number>({}, 1, true), "missing");
  expect("annotated, a value, there", () => annotated<N>({ q: undefined }, 1, true), "undefined");
  expect("annotated, a value, given", () => annotated<N>({ q: 2 }, 1, true), "1");
  expect("a test, missing", () => tested<number>({}, 1), "missing");
  expect("a test, given", () => tested<number>({ q: 2 }, 1), "1");
  expect("one in another, missing", () => nested<number>({ p: 1 }, 1), "missing");
  expect("one in another, there", () => nested<N>({ q: undefined }, 1), "undefined");
  expect("a chain by a generic key", () => keyed(undefined, "tag"), "undefined");
  expect("of no type parameter, missing", () => trimmed([]), "none");
  expect("of no type parameter, a value", () => trimmed([" a "]), "a");
  expect("of no type parameter, at its type", () => plain([]), "missing");
  return failures;
}
