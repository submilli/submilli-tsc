// result: 8|4,6|2a|12|a|6,a|9|a|6|1a|11
// checked again: a check that guessed is followed by one that is told (D-1686)
// What a text of a key reads of an `Object.assign`'s value with a `Record`, and
// whether a key's read may be written back, where what is written has a type that
// is inferred after them: the program is checked again once it is known. A parameter
// of the type `typeof r` is of the value's own type (PRF-289).
type Rec = Record<string, number>;
const marks: Rec = { q: 4, y: 6, x1: 3 };
const made = () => Object.assign({ z: "a" as string | number }, marks);
const r = made();
const s = made();
// `first` is inferred from what `r` reads, and writes it by a type alone.
function first(a: string, n: number) {
  if (n < 0) {
    return 1;
  }
  r[a] = [s[`x${n}`]].map((e) => e + 1)[0] ?? 1;
  return r[`x${n}`];
}
function second(a: string, n: number): number {
  const before = first(a, n - 2);
  return (r[`x${n}`] ?? 0) + before + first(a, n);
}
// Two values that are each written what the other reads.
function there(a: string, n: number) {
  if (n < 0) {
    return 5;
  }
  r[a] = [s[`x${n}`]].map((e) => e)[0] ?? 1;
  return r[`x${n}`];
}
function back(a: string, n: number) {
  if (n < 0) {
    return 5;
  }
  s[a] = [r[`x${n}`]].map((e) => e)[0] ?? 1;
  return s[`x${n}`];
}
// What a callback writes: numbers, and what a key reads.
function numbers(j: string, i: string): string {
  const v = made();
  return [2, 3].map((e) => {
    v[j] = e;
    return (v[`x${i}`] ?? 0) * 2;
  }).join(",");
}
function texts(j: string, k: string, i: string): string {
  const v = made();
  return [2].map((e) => {
    v[j] = v[k];
    return `${e}${v[`x${i}`]}`;
  }).join(",");
}
// A write beside a call that is given its key.
function beside(j: string, k: string): string {
  const v = made();
  const names = ["b"];
  [1].forEach((e) => {
    v[j] = names.includes(j) ? e : v[k];
  });
  return String(v[j]);
}
// By the value's own type.
type Made = ReturnType<typeof made>;
const at = (v: Made, p: string) => v[p];
function own(j: string, k: string): string {
  const v = made();
  const get = (w: typeof v, p: string) => w[p];
  const before = at(v, "y");
  v[j] = v[k];
  return `${String(before)},${String(get(v, j))}`;
}
function counted(i: string): number {
  const v = made();
  let total = 0;
  [1, 2].forEach((e) => {
    v[`x${i}`] = e;
    total += v[`x${i}`] += e;
  });
  return total + 3;
}
function passed(j: string, k: string): string {
  const v = made();
  const same = (w: typeof v): typeof v => w;
  v[j] = v[k];
  return String(same(v)[j]);
}
// What a key reads is of what was assigned to it.
function narrowed(j: string, i: string): string {
  const v = made();
  const w = made();
  const c = (() => v[`x${i}`])();
  w[j] = c;
  v[j] = w[j];
  return String((v[`x${i}`] ?? 0) * 2);
}
// By the type of what a call that is being resolved gives its callback.
function one<T, U>(o: { t: T; a: (e: T) => U; b: (u: U) => string }): string {
  return o.b(o.a(o.t));
}
function resolved(j: string, k: string): string {
  const v = made();
  const n: object = { n: 1 };
  return one({
    t: n,
    a: (e) => (v[j] = v[k], e),
    b: (u) => {
      const get = (_: typeof u) => 1;
      return String(get(v)) + String(v[j]);
    },
  });
}
// Beside a missing value that a type is inferred from, which a check tells too.
let last: number | undefined = 0;
function missing(j: string, i: string): string {
  const v = made();
  const ns: number[] = [1];
  last = ns[5];
  const b = [...[last]];
  v[j] = b[0] ?? 2;
  const read: number = [1].map((e) => {
    v[j] = [b[0]].map((x) => x ?? e)[0];
    return v[`x${i}`];
  })[0];
  return String(read) + String(b.length);
}
function main(): string {
  return [
    String(second("x1", 1)),
    numbers("x1", "1"),
    texts("x1", "z", "1"),
    String(there("x1", 1) * 2 + back("x1", 1) * 2),
    beside("x1", "z"),
    own("x1", "z"),
    String(counted("1")),
    passed("x1", "z"),
    narrowed("x1", "1"),
    resolved("x1", "z"),
    missing("x1", "1"),
  ].join("|");
}
