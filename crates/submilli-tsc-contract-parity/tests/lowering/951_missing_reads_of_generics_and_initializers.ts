// result: 0
// Row `missing-value` (INT-010), upstream's front-end test
// `generics_and_initializers.ts` (SUB-2148) as a script: a value typed
// with a type parameter may be a present `undefined`, which is not a
// missing one: a local holding such a read keeps a present flag. And the
// initializers of class fields and static fields take a missing read
// where their type names `undefined`; so does a parameter's written
// default whose type names it, which TypeScript narrows to `T`, its later
// reads checked (row `missing-read-storage`, INT-141; a module-level
// binding's: script 958), and an unannotated one's, of no `undefined`,
// throws.
let failures = 0;
function check(ok: boolean, what: string): void {
  if (!ok) {
    console.log(what);
    failures++;
  }
}
const XS: number[] = [];
class Holder {
  static s: number | undefined = XS[4];
  f: number | undefined = XS[1];
  g?: number = XS[2];
}
interface Item {
  name: string;
}
function nth<T>(xs: T[], i: number): T | undefined {
  const v = xs[i];
  if (v === undefined) return undefined;
  return v;
}
function getOr<V>(m: Record<string, V>, k: string, d: V): V {
  const hit = m[k];
  if (hit !== undefined) return hit;
  return d;
}
function unannotatedDefault(x = XS[5]): number {
  return x + 1;
}
function patternParam([o]: Item[]): string {
  for (let i = 0; i < 1; i++) {
    o = o;
  }
  return o.name;
}
function withDefault(x: number | undefined = XS[3]): string {
  return x === undefined ? "none" : String(x);
}
function swap<T>(a: T[], i: number, j: number): void {
  const t = a[i];
  a[i] = a[j];
  a[j] = t;
}
function firstOf<T>(a: T[]): T {
  const x: T | undefined = a[0];
  return x as T;
}
function read<T>(r: Record<string, T>, k: string): T {
  return r[k];
}
function errorName(f: () => void): string {
  try {
    f();
  } catch (e) {
    return e instanceof Error ? e.name : "not an error";
  }
  return "";
}
function errorMessage(f: () => void): string {
  try {
    f();
  } catch (e) {
    return e instanceof Error ? e.message : "not an error";
  }
  return "";
}
function main(): number {
  const holder = new Holder();
  check(holder.f === undefined && holder.g === undefined, "class field initializers");
  check(withDefault() === "none", "an annotated parameter default takes the value as `undefined`");
  check(withDefault(2) === "2", "an annotated parameter default not taken");
  check(Holder.s === undefined, "a static field initializer");
  check(nth([1], 5) === undefined, "a generic local checked later");
  check(getOr<number>({}, "k", 5) === 5, "a generic record read checked later");
  check(errorName(() => { unannotatedDefault(); }) === "MissingValueError", "an unannotated default reads the value");
  check(errorName(() => { patternParam([]); }) === "MissingValueError", "a pattern parameter checks the value");
  const values: (number | undefined)[] = [1, undefined];
  swap(values, 0, 1);
  check(values[0] === undefined && values[1] === 1, "a present undefined element is swapped");
  check(firstOf([undefined]) === undefined, "a present undefined element is returned");
  const record: Record<string, string | undefined> = { k: undefined };
  check(read(record, "k") === undefined, "a present undefined value");
  const missing = errorMessage(() => { read(record, "zz"); });
  check(missing === "key \"zz\" is missing from `r`; use `r[key] ?? …` or check `key in r` first", "a missing value at a type parameter");
  const xs: { name: string }[] = [];
  check((xs[0] && xs[0].name || "or") === "or", "&& on the left of ||");
  return failures;
}
