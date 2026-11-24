// result: 0
// Casts and assertions wherever a value is (INT-023): a receiver, a
// callee, a method's receiver, an element's receiver and key, a spread,
// a template's substitution, a condition, an operand, an argument, a
// return, a `typeof`, a double assertion through `unknown` (O-41), and
// `<T>x`.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
type P = { x: number };
function first(u: unknown): number {
  return (u as number[])[0];
}
function take(n: number): number {
  return n * 2;
}
function main(): number {
  const s: unknown = "abc";
  check((s as string).length === 3, 1);
  check((s as string).toUpperCase() === "ABC", 2);
  check((take as typeof take)(1) === 2, 3);
  check(first([4, 5]) === 4, 4);
  const xs: unknown = [1, 2];
  const k: unknown = 1;
  check((xs as number[])[k as number] === 2, 5);
  const copy = [...(xs as number[]), 3];
  check(copy.length === 3, 6);
  check(`${s as string}!` === "abc!", 7);
  const flag: unknown = true;
  check((flag as boolean) ? true : false, 8);
  check((k as number) + 1 === 2, 9);
  check(take(k as number) === 2, 10);
  check(typeof (s as string) === "string", 11);
  const p = ({ x: 1 } as unknown) as P;
  check(p.x === 1, 12);
  check(<number>(k as number) === 1, 13);
  check(((s as string) satisfies string).length === 3, 14);
  const parts = (s as string).split("");
  check(parts.length === 3, 15);
  return failed;
}
