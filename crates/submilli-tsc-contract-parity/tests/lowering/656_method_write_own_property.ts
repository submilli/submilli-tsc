// result: 99,990,1,10|true,false,true,true|custom,custom,[object Object]|custom-err,custom-err,Error: ok|55,550,10,true|7,4|6,6|9,2
// A method written (INT-070, CD-022 (2)): the instance's own property over
// the prototype's method, which another instance does not see; of a
// member every object has (`toString`), of a class of the script and of
// an `Error`; through `super` (JavaScript's `[[Set]]` from the base's
// prototype writes the instance's own) and `this`; by a key of a type
// parameter; as a value used.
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
    super.m = f;
  }
}
class Swap {
  m(): number {
    return 4;
  }
  swap(): void {
    this.m = (): number => 7;
  }
}
class K {
  x = 1;
  m(): number {
    return 2;
  }
}
function put<Key extends "x" | "m">(k: K, key: Key, v: K[Key]): void {
  k[key] = v;
}
class Plain {
  a = 1;
}
function main(): string {
  const b1 = new Base();
  const b2 = new Base();
  b1.m = (): number => 99;
  const first = [b1.m(), b1.call(), b2.m(), b2.call()].map(String).join(",");
  const own = [Object.hasOwn(b1, "m"), Object.hasOwn(b2, "m"), "m" in b1, "m" in b2].map(String).join(",");
  const p = new Plain();
  p.toString = (): string => "custom";
  const strings = [p.toString(), String(p), String(new Plain())].join(",");
  const e1 = new Error("boom");
  e1.toString = (): string => "custom-err";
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
  const f = (v.m = (): number => 6);
  const used = [f(), v.m()].map(String).join(",");
  const k = new K();
  const other = new K();
  put(k, "m", (): number => 9);
  const keyed = [k.m(), other.m()].map(String).join(",");
  return [first, own, strings, errors, supers, swaps, used, keyed].join("|");
}
