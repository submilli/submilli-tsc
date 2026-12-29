// result: 1 2 1 a|a|a|1 8 7y 2346 mm9 2
// What `Object.assign` and the copies of its value give where the rules of
// PRF-217 accept them: a key read off a spread, a rest and another
// `Object.assign` of the value, beside members whose types are inferred, a
// generic function passed as a value, and the repairs.
interface MyErr extends Error {
  code: number;
}
const marks: Record<string, number> = {};
const list: number[] = [];
class A {
  x = 1;
  z = [1].length > 0 ? "z" : 0;
  // A read whose type a member's is inferred from.
  read(k: string) {
    return keyed(new A(), k);
  }
}
const holder = {
  x: 2,
  inner: {
    f(k: string) {
      return keyed(holder, k);
    },
  },
};
const table = { 0: 1, 1: (n: number) => at(n) };
function at(i: number) {
  return Object.assign(table, list)[i];
}
function keyed<T extends object>(t: T, k: string) {
  return Object.assign(t, marks)[k];
}
function spreads(k: string): string {
  const value = Object.assign({ n: 1, z: "a" as string | number }, marks);
  const copy = { ...value };
  const { n, ...rest } = copy;
  const again = Object.assign({}, new A(), copy);
  const v: string | number = copy[k];
  return `${v}|${rest[k]}|${again[k]}|${n}`;
}
const twice = (n: number) => n * 2;
function called(k: string): number {
  const v = Object.assign({ x: 1, twice }, marks)[k];
  return typeof v === "function" ? v(4) : v;
}
function written(i: number): string {
  const r = Object.assign({ 5: "x" as string | number }, [1, 2]);
  r[i] = 7;
  r[5] = "y";
  return `${r[i]}${r[5]}`;
}
function clone<T extends object>(t: T) {
  return Object.assign({}, t);
}
function clones(): string {
  const own: (p: { a: number }) => { a: number } = clone;
  const all = [{ a: 3 }, { a: 4 }].map(clone);
  const made = clone({ a: 5, m: () => 6 });
  return `${own({ a: 2 }).a}${all.map((one) => one.a).join("")}${made.m()}`;
}
// The repair of a copy of an error: its properties by name.
function failure(e: MyErr): string {
  const copy = { message: e.message, code: e.code };
  const { ...rest } = copy;
  return `${rest.message}${clone({ message: e.message }).message}${copy.code}`;
}
function run<T>(k: () => T): T {
  return k();
}
function set(): number {
  const u: { xs: { id: number }[] } = { xs: [] };
  Object.assign(u, { xs: run(() => [1, 2].map((id) => ({ id }))) });
  return u.xs.length;
}
function main(): string {
  const e = Object.assign(new Error("m"), { code: 9 });
  return [
    String(new A().read("x")),
    String(holder.inner.f("x")),
    String(at(0)),
    spreads("z"),
    String(called("twice")),
    written(0),
    clones(),
    failure(e),
    String(set()),
  ].join(" ");
}
