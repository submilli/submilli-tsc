// result: 99,990,1,10|true,false,true,true|custom,custom,[object Object]|custom-err,custom-err,Error: ok|55,550,10,true|7,4|6,6|9,2
// A method replaced (INT-070, CD-022 (2)): the instance's own property
// over the prototype's method, which another instance does not see; of a
// member every object has (`toString`), of a class of the script and of
// an `Error`; of `this` in a subclass's method and in the class's own; by
// a key of a type parameter. (PRF-024, D-949) method-slot-write: an
// assignment of a method is rejected since (a write through `super`, of
// `this`, by the key, as a value used); `Object.assign` writes the
// instance's own property alike, JavaScript's `[[Set]]`.
// (PRF-158) method-write-by-call: the source is held as an `object`,
// whose type names no method.
class Base {
  a = 1;
  m(): number {
    return 1;
  }
  call(): number {
    return this.m() * 10;
  }
}
class Derived extends Base {
  over(f: () => number): void {
    Object.assign(this, { m: f } as object);
  }
}
class Swap {
  m(): number {
    return 4;
  }
  swap(): void {
    Object.assign(this, { m: (): number => 7 } as object);
  }
}
class K {
  x = 1;
  m(): number {
    return 2;
  }
}
function put<Key extends "x" | "m">(k: K, key: Key, v: K[Key]): void {
  Object.assign(k, { [key]: v });
}
class Plain {
  a = 1;
}
function main(): string {
  const b1 = new Base();
  const b2 = new Base();
  Object.assign(b1, { m: (): number => 99 } as object);
  const first = [b1.m(), b1.call(), b2.m(), b2.call()].map(String).join(",");
  const own = [Object.hasOwn(b1, "m"), Object.hasOwn(b2, "m"), "m" in b1, "m" in b2].map(String).join(",");
  const p = new Plain();
  Object.assign(p, { toString: (): string => "custom" } as object);
  const strings = [p.toString(), String(p), String(new Plain())].join(",");
  const e1 = new Error("boom");
  Object.assign(e1, { toString: (): string => "custom-err" } as object);
  const errors = [e1.toString(), String(e1), String(new Error("ok"))].join(",");
  const s1 = new Derived();
  const s2 = new Derived();
  s1.over((): number => 55);
  const supers = [s1.m(), s1.call(), s2.call(), Object.hasOwn(s1, "m")].map(String).join(",");
  const w = new Swap();
  const fresh = new Swap();
  w.swap();
  const swaps = [w.m(), fresh.m()].map(String).join(",");
  const v = new Base();
  const f = (): number => 6;
  Object.assign(v, { m: f } as object);
  const used = [f(), v.m()].map(String).join(",");
  const k = new K();
  const other = new K();
  put(k, "m", (): number => 9);
  const keyed = [k.m(), other.m()].map(String).join(",");
  return [first, own, strings, errors, supers, swaps, used, keyed].join("|");
}
