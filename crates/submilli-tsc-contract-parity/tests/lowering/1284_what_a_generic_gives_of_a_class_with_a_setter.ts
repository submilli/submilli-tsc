// result: 0
// A class with a setter alone given to a generic, to `Object.assign` and to a
// cast (PRF-111, I-1045): what reads no write-only property is TypeScript's.
class W {
  v = 1;
  set w(n: number) {
    this.v = n;
  }
}
class X extends W {
  override get w(): number {
    return 9;
  }
  override set w(n: number) {
    this.v = n;
  }
}
function get<T, K extends keyof T>(o: T, k: K): T[K] {
  return o[k];
}
function set<T, K extends keyof T>(o: T, k: K, v: T[K]): T[K] {
  o[k] = v;
  return v;
}
function ro<T>(x: T): Readonly<T> {
  return x;
}
function pick<T, K extends keyof T>(o: T, ...ks: K[]): Pick<T, K> {
  return ks.length > 0 ? o : o;
}
function main(): number {
  const o = new W();
  if (get(o, "v") !== 1 || get(new X(), "w") !== 9) return 1;
  if (set(o, "w", 3) !== 3 || o.v !== 3) return 2;
  if (ro(o).v !== 3 || ro(new X()).w !== 9) return 3;
  const { v } = pick(o, "v", "w");
  if (v !== 3) return 4;
  const r = Object.assign(new W(), { w: 4 });
  const before = String(r.v);
  r.w = 5;
  if (before + String(r.v) !== "45") return 5;
  const w: W = new X();
  if ((w as X).w !== 9 || (o as { v: number }).v !== 3) return 6;
  return 0;
}
