// result: 0
// Keys (INT-019): numeric property names written in an object literal and
// read by number, an enum member as a computed key, and a number key of a
// `Record` written and read by its property name.
enum K { A = 1, B = 2 }
function main(): number {
  const o = { 1: "one", 0x10: "sixteen", "two words": 2 };
  if (o[1] !== "one" || o[16] !== "sixteen" || o["two words"] !== 2) return 1;
  const byEnum: Record<number, string> = { [K.A]: "a" };
  if (byEnum[1] !== "a") return 2;
  const m: Record<string, number> = {};
  m[K.B] = 3;
  if (m["2"] !== 3) return 3;
  return 0;
}
