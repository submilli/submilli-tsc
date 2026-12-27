// warns: `toString` of the type `(radix: number) => string` is not used by string conversion, which calls `toString(): string`
// warns: `toJson` of the type `() => { z: number; }` is not used by `JSON.stringify`, which calls `toJson(): string`
// result: [object Object] {"a":1}
// Row `to-string-shape` (O-17, PRF-008): a `toString` or `toJson` that no
// conversion can call as `(): string` is an ordinary member, and conversions
// use the value's own form (upstream issue SUB-2844).
class C {
  toString(radix: number): string {
    return "r" + String(radix);
  }
}
class K {
  a = 1;
  toJson(): { z: number } {
    return { z: 3 };
  }
}
function main(): string {
  return String(new C()) + " " + JSON.stringify(new K());
}
