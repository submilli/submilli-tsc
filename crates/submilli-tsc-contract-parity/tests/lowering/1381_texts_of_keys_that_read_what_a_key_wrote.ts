// result: 6aastring|aa|aaaa|aaaa|15|numbernumbernumber6
// A text of a key (`` r[`x${i}`] ``) reads off an `Object.assign`'s value with a
// `Record` what a write by another key may have put there, and what no such
// write may reach is TypeScript's (PRF-281).
type Rec = Record<string, number>;
const marks: Rec = { q: 4, y: 6, x1: 3 };
const made = () => Object.assign({ z: "a" as string | number }, marks);
function id<T>(v: T): T {
  return v;
}
// The key that is written may be the one that the text gives.
function reads(j: string, k: string, i: string, n: number): string {
  const r = made();
  const before = r[`x${i}`] * 2;
  r[j] = r[k];
  const v = r[`x${i}`];
  const w = r[`x${n}`];
  return `${before}${v}${String(w)}${typeof r[`${j}`]}`;
}
// A test of the part by a constant, a guard and a literal.
const known = "x1";
const isX1 = (s: string): s is "x1" => s === "x1";
function tested(j: string, k: string, i: string, n: number): string {
  const r = made();
  r[j] = r[k];
  const a = i === known ? String(r[`${i}`]) : "";
  const b = isX1(i) ? String(r[`${i}`]) : "";
  const c = i === "x1" ? String(r[`${i}`]) : "";
  const d = n === 1 ? String(r[`x${n}`]) : "";
  return a + b + c + d + String(r[`${known}`]);
}
// What a text writes: what a key reads, and what another text reads.
function written(j: string, k: string, i: string): string {
  const r = made();
  r[`x${i}`] = r[k];
  const first = r[`x${i}`];
  r[`w${i}`] = r[`x${i}`];
  r[`v${i}`] = id(r[`w${i}`]);
  return `${first}${r[`w${i}`]}${r[`v${i}`]}${r[j]}`;
}
// Through a copy, another name, a choice and an inner function.
function through(j: string, k: string, i: string): string {
  const r = made();
  r[j] = r[k];
  const c = { ...r };
  const s = r;
  const get = (p: string) => r[`x${p}`];
  return `${c[`x${i}`]}${s[`x${i}`]}${(i ? r : s)[`x${i}`]}${get(i)}`;
}
// No write may put a text there: the read is a number, and is multiplied.
function apart(j: string, k: string, i: string): number {
  const r = made();
  const other = made();
  other[j] = other[k];
  r[`w${i}`] = r[k];
  r[j] = 5;
  return r[`x${i}`] * 2 + r[`x${i}`];
}
function counted(): string {
  const r = made();
  let out = "";
  for (let n = 0; n < 3; n += 1) {
    r[`x${n}`] = n;
    r[`x${n}`] += 1;
    out += typeof r[`x${n}`];
  }
  return `${out}${r[`x${2}`] * 2}`;
}
function main(): string {
  const [j, k, i] = ["x1", "z", "1"];
  return [reads(j, k, i, 1), tested(j, k, i, 1), written(j, k, i), through(j, k, i), String(apart(j, k, i)), counted()].join("|");
}
