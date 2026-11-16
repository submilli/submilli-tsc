// result: 0
// A spread of a written one-property literal and a property in
// parentheses (INT-019): the literal is a spread like any (not a
// property's own source), and the value in parentheses is the property's.
function main(): number {
  const x = 3;
  const o = { ...{ a: 1 }, b: (x), c: { d: 2 } };
  const p = { ...{ v: (x) } };
  if (o.a + o.b + o.c.d !== 6) return 1;
  if (p.v !== 3) return 2;
  return 0;
}
