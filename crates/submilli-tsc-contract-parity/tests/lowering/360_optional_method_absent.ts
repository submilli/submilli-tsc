// throws: TypeError
// A call of an optional method that is absent (INT-036): JavaScript's
// `TypeError` (the value called is `undefined`), which the non-null
// assertion's check throws too (O-42).
interface Shape {
  area?(): number;
  sides(): number;
}
function measure(s: Shape): number {
  return s.area!();
}
function main(): number {
  const s: Shape = { sides: () => 4 };
  return measure(s);
}
