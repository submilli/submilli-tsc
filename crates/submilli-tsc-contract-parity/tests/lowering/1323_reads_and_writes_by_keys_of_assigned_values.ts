// result: x|x|1|x|1|x|x|1 q4,ya,z6|string|6 133,7,71string,71number72,49001225,ab3,NaN,1225:2 8number18 functionnumber number object5 32 992
// What a key reads and writes of an `Object.assign`'s value (PRF-234): a read
// of one written back, in each form that TypeScript takes, what an operator
// makes of a text that the value holds, and a key's reads of members whose
// functions return the read.
const list: number[] = [1, 2, 3];
const marks: Record<string, number> = { q: 4, y: 6 };
const no = (): boolean => false;
function set<T, K extends keyof T>(o: T, k: K, v: T[K]): void {
  o[k] = v;
}
function update<T, K extends keyof T>(o: T, k: K, v: (old: T[K]) => T[K]): void {
  o[k] = v(o[k]);
}
function each<T, K extends keyof T>(o: T, k: K, ...v: T[K][]): void {
  for (const x of v) {
    o[k] = x;
  }
}
type Keys<T> = { [K in keyof T]: T[K] };
// The value holds the text at 5, which TypeScript reads as a `number`.
function written(i: number, j: number, text: number): string {
  const r = Object.assign({ 5: "x" as string | number }, list);
  r[j] = r[text];
  const first = `${r[j]}`;
  [r[i], r[j]] = [r[j], r[i]];
  for (r[2] of [r[text]]) {
    set(r, text, r[j]);
  }
  update(r, j, (old) => old);
  each(r, 7, 8, r[i]);
  const copy: Keys<typeof r> = r;
  copy[8] = copy[2];
  let last = r[i];
  last = r[text];
  r[9] = last;
  return `${first}|${r[i]}|${r[j]}|${r[2]}|${r[text]}|${r[7]}|${r[8]}|${r[9]}`;
}
// A `Record`'s value that keys alone read holds a text beside its numbers.
function kept(j: string, k: string): string {
  const r = Object.assign({ z: "a" as string | number }, marks);
  const t = r[k];
  r[k] = r[j];
  r[j] = t;
  const found: string[] = [];
  for (const n in r) {
    found.push(`${n}${r[n + ""]}`);
  }
  return `${found.sort().join(",")}|${typeof r[j]}|${r.z}`;
}
// ToNumeric, and a `+=` that joins a text.
function counted(i: number, text: number, word: number): string {
  const r = Object.assign({ 5: "7" as string | number, 4: "ab" as string | number }, list);
  const out: string[] = [];
  out.push(`${r[i]++}${++r[i]}${r[i]--}`);
  r[i] += 5;
  out.push(`${r[i]}`);
  r[text] += 1;
  out.push(`${r[text]}${typeof r[text]}`);
  out.push(`${r[text]++}${typeof r[text]}${r[text]}`);
  r[text] -= 2;
  r[text] **= 2;
  out.push(`${r[text]}${(r[text] /= 4)}`);
  r[word] += list.length;
  out.push(`${r[word]}`);
  r[word]--;
  out.push(`${r[word]}`);
  let calls = 0;
  const key = (): number => {
    calls++;
    return text;
  };
  r[key()] += calls;
  r[key()]--;
  out.push(`${r[text]}:${calls}`);
  return out.join(",");
}
function records(k: string): string {
  const r = Object.assign({ z: "8" as string | number }, marks);
  const before = r[k]++;
  r[k] *= 2;
  return `${before}${typeof before}${r[k]}`;
}
// Functions that return the read of what holds them.
const own = {
  y: 1,
  read(k: string) {
    return Object.assign({}, own, marks)[k];
  },
};
const inner = { f: () => outer.read("y") };
const outer = {
  read: (k: string) => {
    if (no()) {
      return { f: () => 1 };
    }
    const r = Object.assign({ z: inner, y: 1 }, marks);
    return r[k] ?? { f: () => 2 };
  },
};
function rd<T extends object>(t: T, k: string) {
  return Object.assign(t, marks)[k];
}
const nested = { f: () => ({ v: rd({ z: nested, y: 1 }, "z"), n: 5 }) };
class Store {
  size = 3;
  get all() {
    return { v: rd(new Store(), "size"), n: 2 };
  }
}
function resolved(v: number | { resolve: () => number }): number {
  return typeof v === "number" ? v : v.resolve();
}
function copied(k: string): string {
  const theme = { resolve: () => 9 };
  const all = { ...Object.assign({ theme, width: 2 }, marks) };
  const { width, ...rest } = all;
  return `${resolved(all[k])}${resolved(rest[k])}${width}`;
}
function main(): string {
  const got = outer.read("z");
  return [
    written(0, 1, 5),
    kept("y", "z"),
    counted(0, 5, 4),
    records("z"),
    typeof own.read("read") + typeof own.read("y"),
    typeof got === "number" ? "none" : typeof got.f(),
    typeof nested.f().v + nested.f().n,
    `${new Store().all.v}${new Store().all.n}`,
    copied("theme"),
  ].join(" ");
}
