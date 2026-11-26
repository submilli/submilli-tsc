// throws: TypeError: 3
// A failing run after a computed generic member (INT-080, I-263).
const k = "z";
function main(): number {
  const o: { z(x: number): number } = { [k]<T>(x: T): T { return x; } };
  throw new TypeError(String(o.z(3)));
}
