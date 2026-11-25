// result: 0
// An element of a class's instance by a key of a type parameter (row
// `class-generic-key`, INT-064): `c[k]` of a `K extends keyof C`, read
// and written by the key's name, a field's and an accessor's (its getter
// runs); a method's called at once and tested; `this[k]` in a method; a
// key of a generic class's instance; in an optional chain; and the
// statics of a class by a key whose bound names them, read, written and
// updated.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class P {
  a: number = 1;
  b: string = "x";
  get c(): number {
    return 5;
  }
  m(): number {
    return 9;
  }
  n(): number {
    return this.a + 20;
  }
}
class G<T> {
  constructor(public v: T, public w: number) {}
}
class Self {
  x = 1;
  y = 2;
  pick<K extends "x" | "y">(k: K): number {
    return this[k];
  }
  put<K extends "x" | "y">(k: K, v: number): void {
    this[k] = v;
  }
}
function get<K extends "a" | "b" | "c">(p: P, k: K): P[K] {
  return p[k];
}
function call<K extends "m" | "n">(p: P, k: K): number {
  return p[k]();
}
function test<K extends keyof P>(p: P, k: K): boolean {
  return typeof p[k] === "function";
}
function chained<K extends "a" | "b">(p: P | undefined, k: K): P[K] | -1 {
  return p?.[k] ?? -1;
}
class S {
  static x = 1;
  static y = 2;
  static twice<K extends "x" | "y">(k: K): number {
    return this[k] * 2;
  }
}
function sread<K extends "x" | "y">(k: K): number {
  return S[k] + 1;
}
function sbump<K extends "x" | "y">(k: K): void {
  S[k] += 10;
}
function sone<K extends "x">(k: K): number {
  S[k] = S[k] * 3;
  return S[k];
}
function set<K extends "a">(p: P, k: K, v: P[K]): void {
  p[k] = v;
}
function gv<T, K extends keyof G<T>>(g: G<T>, k: K): G<T>[K] {
  return g[k];
}
function main(): number {
  const p = new P();
  check(get(p, "a") === 1 && get(p, "b") === "x", 1);
  check(get(p, "c") === 5, 2);
  check(test(p, "m") && !test(p, "a") && call(p, "n") === 21 && call(p, "m") === 9, 3);
  set(p, "a", 4);
  check(p.a === 4, 4);
  check(gv(new G("s", 3), "w") === 3 && gv(new G("s", 3), "v") === "s", 5);
  const s = new Self();
  s.put("y", 7);
  check(s.pick("y") === 7 && s.pick("x") === 1, 6);
  check(chained(p, "b") === "x" && chained(undefined, "a") === -1, 7);
  sbump("y");
  check(sread("x") === 2 && sread("y") === 13 && S.twice("y") === 24, 8);
  check(sone("x") === 3 && S.x === 3, 9);
  return failed;
}
