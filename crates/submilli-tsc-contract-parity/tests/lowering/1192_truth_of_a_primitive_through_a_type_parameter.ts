// result: 0
// The truth of a value that may be a primitive its type does not name (row
// `empty-object-route-truthiness`, O-190): one that a type parameter brings
// to `Readonly<T>`, to a mapped type of keys that may be none, to an interface
// that names one, and to an array-like of one, where `||`, `&&`, `!` and a
// condition keep what the falsy value gives.
// A record that is one, tested by its truth as options are, a guard of one
// and a filter of the missing ones run as TypeScript types them. And a type
// declared in a generic function that its literal's own type parameter does
// not reach (row `shared-contextual-type-parameters`, I-782).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function orDefault<T extends number>(r: Readonly<T>, d: string): string {
  return String(r || d);
}
interface Box<T> {
  valueOf(): T;
}
function pick<T>(b: Box<T>, d: string): string {
  return String(b || d);
}
function both<T>(b: Box<T>, y: string): string {
  const v = b && y;
  return String(v);
}
interface Indexed<T> {
  readonly length: number;
  readonly [i: number]: T;
}
function empty<T>(a: Indexed<T>): boolean {
  if (a) {
    return false;
  }
  return !a;
}
function some<T, K extends keyof T>(r: Pick<T, K>, d: string): string {
  return String(r || d);
}
function named<T extends string>(
  r: { readonly [K in T]: () => string },
  d: string,
): string {
  return String(r || d);
}
type Env = Record<string, string>;
interface Config {
  env?: Env;
}
function home(c: Config): string {
  return c.env ? (c.env["HOME"] ?? "none") : "no env";
}
function read(env: Env | undefined): string {
  const v = env && env["HOME"];
  return typeof v === "string" ? v : "-";
}
function withDefaults(env?: Env): number {
  return Object.keys(env || {}).length;
}
function isRecord(v: unknown): v is Record<string, unknown> {
  return !!v && typeof v === "object";
}
function keysOf(v: unknown): number {
  return isRecord(v) ? Object.keys(v).length : -1;
}
function present(xs: (Env | undefined)[]): Env[] {
  return xs.filter((x) => !!x);
}
type Res =
  | { data: Record<string, number>; error?: undefined }
  | { data?: undefined; error: string };
function failures(rs: Res[]): string[] {
  return rs.filter((r) => !r.data).map((r) => r.error ?? "?");
}
function shout(v: string | Env): string {
  if (typeof v === "object") {
    return String(Object.keys(v).length);
  }
  return v.toUpperCase();
}
function id<T>(x: T): T {
  interface Node<V> {
    v: V;
    next?: Node<V>;
  }
  type Pair<V> = [V, { v: V }];
  const list: Node<number> = { v: 1, next: { v: 2 } };
  const pair: Pair<string> = ["a", { v: "b" }];
  const inner: typeof id = (y) => {
    check(list.v + (list.next?.v ?? 0) === 3, 20);
    check(pair[0] + pair[1].v === "ab", 21);
    return y;
  };
  return inner(x);
}
function main(): number {
  check(orDefault(0, "d") === "d" && orDefault(3, "d") === "3", 1);
  check(pick<number>(0, "d") === "d" && pick<string>("s", "d") === "s", 2);
  check(both<string>("", "y") === "" && both<number>(1, "y") === "y", 3);
  check(empty<string>("") && !empty<string>("a") && !empty([1]), 4);
  check(home({}) === "no env" && home({ env: {} }) === "none", 5);
  check(home({ env: { HOME: "/h" } }) === "/h", 6);
  check(read(undefined) === "-" && read({ HOME: "/h" }) === "/h", 7);
  check(withDefaults() === 0 && withDefaults({ a: "1" }) === 1, 8);
  check(keysOf({ a: 1 }) === 1 && keysOf(null) === -1 && keysOf("s") === -1, 9);
  check(present([{ a: "1" }, undefined, {}]).length === 2, 10);
  check(some<number, "toFixed">(0, "d") === "d", 13);
  check(named<"toString">(0, "d") === "d", 14);
  check(failures([{ data: {} }, { error: "e" }]).join() === "e", 15);
  check(shout("a") === "A" && shout({ a: "1" }) === "1", 11);
  check(id(3) === 3 && id("s") === "s", 12);
  return failed;
}
