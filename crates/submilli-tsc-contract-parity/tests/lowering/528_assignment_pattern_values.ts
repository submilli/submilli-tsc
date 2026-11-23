// result: 0
// Assignment patterns used as values (INT-059): the value is the right
// operand, evaluated once, after which the targets hold their parts; as
// an operand, a declaration's value, an argument, a returned value, a
// condition, chained, and at the top level.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
let ta = 0;
let tb = "";
const top = ([ta, tb] = [3, "t"]);
function operands(): string {
  let a = 0;
  let b = 0;
  const xs = [1, 2, 3];
  const n = ([a, b] = xs).length;
  let c = 0;
  const r = ({ c } = { c: 4 });
  return `${n}${a}${b}${c}${r.c}`;
}
function once(): string {
  let calls = 0;
  const make = (): [number, number] => {
    calls++;
    return [calls, calls * 10];
  };
  let a = 0;
  let b = 0;
  const held = ([a, b] = make());
  return `${calls}${a}${b}${held[1]}`;
}
function argumentsAndReturns(): string {
  let a = 0;
  const take = (v: number[]): number => v[2];
  const m = take([a] = [7, 8, 9]);
  let k = "";
  const give = (): { k: string } => ({ k } = { k: "z" });
  const given = give();
  return `${m}${a}${given.k}${k}`;
}
function chained(): string {
  let d = 0;
  let e = 0;
  let f = 0;
  [d] = [e] = [f] = [11];
  return `${d}${e}${f}`;
}
function conditions(): string {
  let a = 0;
  let out = "";
  if (([a] = [0])[0] === 0) {
    out += "zero";
  }
  let n = 0;
  while (([n] = [n + 1])[0] < 3) {
    out += n;
  }
  return out + a;
}
function main(): number {
  check(top[0] === 3 && ta === 3 && tb === "t", 1);
  check(operands() === "31244", 2);
  check(once() === "111010", 3);
  check(argumentsAndReturns() === "97zz", 4);
  check(chained() === "111111", 5);
  check(conditions() === "zero120", 6);
  return failed;
}
