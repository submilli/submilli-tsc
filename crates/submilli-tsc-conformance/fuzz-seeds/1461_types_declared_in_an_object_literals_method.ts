// result: null number|null string|1 null|12a 23b|1 2 2 a,k1|a 1|k1 2|three three|s3
// Types declared in the body of an object literal's method, generic or not, and
// in a generic closure (INT-461); an interface whose member is keyed by a
// `const` of type `string` or `number`, an index signature.
const lines: string[] = [];
function out(...a: unknown[]): void { lines.push(a.map((x) => String(x)).join(" ")); }
const typed: <T>(x: T) => void = (t) => {
  type IsStrings = (typeof t)[] extends string[] ? true : false;
  type Box = { v: typeof t };
  const a: IsStrings | null = null;
  const z: Box = { v: t };
  out(a, typeof z.v);
};
const methods: { f: <T>(x: T) => void; g(n: number): string } = {
  f(t) {
    type Pair = { first: typeof t; second: typeof t | null };
    const p: Pair = { first: t, second: null };
    out(p.first, p.second);
  },
  g(n) {
    interface Row { id: number; next?: Row }
    enum Kind { A = "a", B = "b" }
    const r: Row = { id: n, next: { id: n + 1 } };
    const k: Kind = n > 1 ? Kind.B : Kind.A;
    return `${r.id}${r.next?.id}${k}`;
  },
};
const key: string = "k" + 1;
const place: number = 3;
interface ByKey { [key]: number; a: number }
interface ByPlace { [place]: string }
interface Calls { [key](x: number): string }
function main(): string {
  typed(3);
  typed("a");
  methods.f(1);
  out(methods.g(1), methods.g(2));
  const i: ByKey = { a: 1, k1: 2 };
  out(i.a, i["k1"], i[key], Object.keys(i).join());
  for (const n in i) out(n, i[n]);
  const k: ByPlace = { 3: "three" };
  out(k[3], k[place]);
  const c: Calls = { k1: (x: number) => "s" + x };
  const m = c[key];
  out(m === undefined ? "none" : m(3));
  return lines.join("|");
}
