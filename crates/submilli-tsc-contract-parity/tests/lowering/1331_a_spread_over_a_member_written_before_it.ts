// result: s / s / s / 1
// A spread writes over a member written before it that its type does not list
// (row `spread-over-written-member`, O-654): the value's own member, as in
// JavaScript, whatever type TypeScript gives the read; and one written after
// the spread is the literal's.
function read(x: { a: number }): number {
  return { b: 1, ...x }.b;
}
function kept(x: { a: number }): string {
  const y = { b: 1, ...x };
  return String(y.b);
}
function defaults(x: { a: number }): string {
  const d = { a: 0, b: 1 };
  return String({ ...d, ...x }.b);
}
function after(x: { a: number }): string {
  return String({ ...x, b: 1 }.b);
}
function main(): string {
  const held = { a: 1, b: "s" };
  return [String(read(held)), kept(held), defaults(held), after(held)].join(" / ");
}
