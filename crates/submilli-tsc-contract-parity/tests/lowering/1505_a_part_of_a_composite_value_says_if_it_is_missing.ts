// result: 0
// A local of a type parameter's type that holds a composite value, one part
// of which gives it: a part that may be a read that finds none is listed for
// the back end, and a part that is not is present (INT-617). So where the
// part that gave the value is there, its `undefined` is the value, and where
// it is missing, a use at `T` throws and a check sees `undefined`.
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
type V<T> = { v: T };
function branch<T>(xs: T[], d: T, first: boolean): T {
  const h = first ? xs[0] : d;
  return h;
}
function or<T>(xs: T[], d: T): T {
  const h = xs[0] || d;
  return h;
}
function orRead<T>(d: T, xs: T[]): T {
  const h = d || xs[0];
  return h;
}
function coalesce<T>(d: T, xs: T[]): T {
  const h = d ?? xs[0];
  return h;
}
function and<T>(xs: T[], d: T): T {
  const h = xs[0] && d;
  return h;
}
function andRead<T>(d: T, xs: T[]): T {
  const h = d && xs[0];
  return h;
}
function comma<T>(xs: T[]): T {
  let n = 0;
  const h = (n++, xs[n - 1]);
  return h;
}
function cast<T>(xs: T[]): T {
  const h = xs[0] as T;
  return h;
}
function nested<T>(xs: T[], vs: V<T>[], d: T, first: boolean): T {
  const h = (first ? xs[0] : vs[0]?.v) ?? (d || vs[1]?.v);
  return h;
}
function checked<T>(xs: T[], d: T, first: boolean): string {
  const h = first ? xs[0] : d;
  return h === undefined ? "none" : "some";
}
function main(): number {
  const none: N[] = [];
  const there: N[] = [undefined];
  expect("a branch, there", () => branch<N>(there, 1, true), "undefined");
  expect("a branch, missing", () => branch<N>(none, 1, true), "missing");
  expect("a branch, missing in a number", () => branch<number>([], 1, true), "missing");
  expect("the other branch", () => branch<N>(none, undefined, false), "undefined");
  expect("`||`, to its right", () => or<N>(none, undefined), "undefined");
  expect("`||`, its right there", () => orRead<N>(undefined, there), "undefined");
  expect("`||`, its right missing", () => orRead<N>(0, none), "missing");
  expect("`??`, its right there", () => coalesce<N>(undefined, there), "undefined");
  expect("`??`, its right missing", () => coalesce<N>(undefined, none), "missing");
  expect("`??`, to its left", () => coalesce<N>(0, none), "0");
  expect("`&&`, its left there", () => and<N>(there, 1), "undefined");
  expect("`&&`, its left missing", () => and<N>(none, 1), "missing");
  expect("`&&`, its left given", () => andRead<N>(undefined, none), "undefined");
  expect("`&&`, its right missing", () => andRead<N>(1, none), "missing");
  expect("a comma, there", () => comma<N>(there), "undefined");
  expect("a comma, missing", () => comma<N>(none), "missing");
  expect("a cast, there", () => cast<N>(there), "undefined");
  expect("a cast, missing", () => cast<N>(none), "missing");
  expect("nested, its last there", () => nested<N>(none, [{ v: undefined }, { v: undefined }], 0, true), "undefined");
  expect("nested, its last missing", () => nested<N>(there, [], undefined, false), "missing");
  expect("a check, there", () => checked<N>(there, 1, true), "none");
  expect("a check, missing", () => checked<N>(none, 1, true), "none");
  expect("a check, of a value", () => checked<N>([2], 1, true), "some");
  return failures;
}
