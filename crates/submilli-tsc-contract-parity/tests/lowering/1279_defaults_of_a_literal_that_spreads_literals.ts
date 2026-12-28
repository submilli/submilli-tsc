// result: 0
// A property with a default, of an object literal that spreads literals alone
// (PRF-111, I-930): the default is its value, as no value has it.
function choice(c: boolean): string {
  const { a = 0, b = 2 } = { ...(c ? { a: 1 } : {}) };
  return `${a}${b}`;
}
function guarded(v: number | undefined): string {
  const { a = 0, b = 2 } = { a: 1, ...(v !== undefined && { a: 3 }) };
  return `${a}${b}`;
}
function parameter({ a = 0, b = 2 } = { ...{ a: 1 } }): string {
  return `${a}${b}`;
}
function nested(c: boolean): string {
  const { a = 0, b = 2 } = { ...{ ...(c ? { a: 1 } : null) } };
  return `${a}${b}`;
}
function assigned(c: boolean): string {
  let a: number, b: number;
  ({ a = 0, b = 2 } = { ...(c ? { a: 1 } : undefined) });
  return `${a}${b}`;
}
function within(c: boolean): string {
  const {
    p: { a = 0, b = 2 },
  } = { p: { ...(c ? { a: 1 } : {}) } };
  return `${a}${b}`;
}
function text(s: string): string {
  const { a = 0, b = 2 } = { ...(s && { a: 1 }) };
  return `${a}${b}`;
}
function main(): number {
  if (choice(true) + choice(false) !== "1202") return 1;
  if (guarded(1) + guarded(undefined) !== "3212") return 2;
  if (parameter() + parameter({ a: 5 }) !== "1252") return 3;
  if (nested(true) + nested(false) !== "1202") return 4;
  if (assigned(true) + assigned(false) !== "1202") return 5;
  if (within(true) + within(false) !== "1202") return 6;
  if (text("x") + text("") !== "1202") return 7;
  return 0;
}
