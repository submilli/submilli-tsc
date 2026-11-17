// result: a1|x1|b1
// `+` of a string and a value of type `void` (INT-020's review, round 2):
// a function returning an object is a value of `() => void`, so the value
// may be an object, which JavaScript converts by ToPrimitive, running its
// own `valueOf` (D-275): the operand is the addition's to convert.
interface V { valueOf(): number; }
function one(): number { return 1; }
function mk(): V { return { valueOf: one }; }
function call(f: () => void): string { return "x" + f(); }
function main(): string {
  const f: () => void = mk;
  let s = "b";
  s += f();
  return ["a" + f(), call(mk), s].join("|");
}
