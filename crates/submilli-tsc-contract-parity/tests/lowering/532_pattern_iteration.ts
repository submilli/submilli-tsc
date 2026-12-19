// result: 0
// An array pattern of an iterable that is no array, tuple or string, where
// something of it runs between the iterator's steps (INT-061, D-387): a
// default at any depth of an element that takes a step, a hole's step, an
// assignment's property or element target (its receiver and key before
// its step), a rest's steps, in binding and assignment patterns, as
// statements, as values, as a `for…of`'s head, a parameter's and the top
// level's; a type parameter's value through its bound (of a `Set`'s, of an
// array's or a tuple's by its `values()`, of a string's collected first);
// a computed key between the steps (D-394).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
const top = new Set<number | undefined>([undefined]);
const [ta = (top.add(5), 0), tb, tc = 8] = top;
function defaults(): string {
  // The default runs before the next step, which sees what it added.
  const s = new Set<number | undefined>([undefined]);
  const [a = (s.add(5), 0), b] = s;
  const short = new Set<number>([7]);
  const [c = 1, d = 2, e = 3] = short;
  return `${a}${b}${c}${d}${e}`;
}
function nested(): string {
  const m = new Map<string, number>([["a", 1]]);
  const y: [string, number] = ["y", 9];
  const [[k, v] = ["z", 0], second = y] = m;
  const sets = new Set<number[]>([[1], []]);
  const [[p = 4], [q = 5]] = sets;
  return `${k}${v}${second[0]}${second[1]}${p}${q}`;
}
function holesAndRest(): string {
  const s = new Set<number | undefined>([1, undefined, 3, 4]);
  let log = "";
  const [, b = (log += "b", s.add(9), 7), ...r] = s;
  return `${b}${JSON.stringify(r)}${log}`;
}
function targets(): string {
  const s = new Set<number[]>([[1], [2, 3]]);
  const o: { p: number; q: number } = { p: 0, q: 0 };
  const log: string[] = [];
  const pick = (): { p: number; q: number } => {
    log.push(`${o.p}`);
    return o;
  };
  [[pick().p = 7], [, pick().q = 8]] = s;
  let x: number | undefined = 0;
  let ys: (number | undefined)[] = [];
  const t: { p: number | undefined } = { p: 0 };
  [x = 5, t.p, ...ys] = new Set<number | undefined>([undefined, 2, 3]);
  const value = new Set<string>(["x"]);
  let a = "";
  let b = "";
  const r = ([a, b = "d"] = value);
  return `${o.p}${o.q}${log.join("")}${x}${t.p}${JSON.stringify(ys)}${a}${b}${r.size}`;
}
function params([a = 1, b = 2]: Set<number | undefined>): string {
  return `${a}${b}`;
}
function heads(): string {
  const sets = [new Set<number>([1]), new Set<number>()];
  let out = "";
  for (const [a = 0, b = 5] of sets) {
    out += `${a}${b};`;
  }
  let x = 0;
  let y = 0;
  for ([x = 8, y = 9] of sets) {
    out += `${x}${y};`;
  }
  return out;
}
function generic<S extends Set<number>>(s: S): string {
  const [a = 1, b = 2] = s;
  return `${a}${b}`;
}
function keyBetween(): string {
  const o2 = { a: 2 };
  const s = new Set<{ a: number }>([{ a: 1 }, o2, { a: 3 }]);
  const [{ [(s.delete(o2), "a")]: x }, y] = s;
  return `${x},${y.a}`;
}
function bounds<T extends string, A extends number[], U extends [number, string?]>(s: T, a: A, u: U): string {
  const [p = "x", q = "y"] = s;
  const [m = 1, n = 2] = a;
  const [h = 1, ...r] = u;
  return `${p}${q}${m}${n}${h}${r.length}`;
}
function main(): number {
  check(`${ta},${tb},${tc}` === "0,5,8", 1);
  check(defaults() === "05723", 2);
  check(nested() === "a1y915", 3);
  check(holesAndRest() === "7[3,4,9]b", 4);
  check(targets() === "130152[3]xd1", 5);
  // (PRF-020, D-933) the sets are made at the parameter's element type: a
  // `Set<undefined>` or `Set<number>` does not hold at `Set<number | undefined>`.
  check(params(new Set<number | undefined>([undefined])) + params(new Set<number | undefined>([5, 6])) === "1256", 6);
  check(heads() === "15;05;19;89;", 7);
  check(generic(new Set([7])) === "72", 8);
  check(keyBetween() === "1,3", 9);
  check(bounds("q", [7], [3, "x"]) + bounds("", [], [7]) === "qy7231xy1270", 10);
  return failed;
}
