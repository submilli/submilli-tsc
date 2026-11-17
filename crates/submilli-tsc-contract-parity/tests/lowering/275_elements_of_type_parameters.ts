// result: 0
// An element of a type parameter's value (`o[k]`, `K extends keyof O`):
// tsc's `O[K]`, read and written by the key's name; a bound read by
// index, through its view (INT-031, D-246).
function get<O, K extends keyof O>(o: O, k: K): O[K] { return o[k]; }
function set<O, K extends keyof O>(o: O, k: K, v: O[K]): void { o[k] = v; }
function pick<O extends { a: number; b: number }>(o: O, k: "a" | "b"): number { return o[k]; }
function look<R extends Record<string, number>>(r: R, k: string): number { return r[k]; }
function at<T extends number[]>(t: T, i: number): number { return t[i]; }
function ch<S extends string>(s: S, i: number): string { return s[i]; }
function deep<O, K1 extends keyof O, K2 extends keyof O[K1]>(o: O, a: K1, b: K2): O[K1][K2] { return o[a][b]; }
function main(): number {
  const o = { a: 1, b: 2 };
  if (get(o, "b") !== 2) return 1;
  set(o, "a", 5);
  if (o.a !== 5) return 2;
  if (pick(o, "a") !== 5) return 3;
  if (look({ x: 3 }, "x") !== 3) return 4;
  if (at([4, 5], 1) !== 5) return 5;
  if (deep({ p: { q: 7 } }, "p", "q") !== 7) return 6;
  if (ch("ab", 1) !== "b") return 7;
  return 0;
}
