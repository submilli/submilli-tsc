// result: 0
// A spread into a call of a function's value passes what the list holds
// (INT-459, D-1834): no `undefined` for an element left out, which a function
// of a rest parameter counts.
let failed = 0;
function check(id: number, actual: string, expected: string): void {
  if (actual !== expected) {
    console.log(`${id}: ${actual}`);
    if (failed === 0) {
      failed = id;
    }
  }
}
type F = (a: string, b?: number) => number;
type G = (a?: number, b?: number, c?: number) => number;
function many(...xs: unknown[]): number {
  return xs.length;
}
function pass(f: G, ...xs: [number?, number?]): number {
  return f(...xs);
}
let effects: string[] = [];
function pair(): [string, number?] {
  effects.push("pair");
  return ["x"];
}
function optional(a: string, b?: number): string {
  return `${a}${b}`;
}
// A property's function is called with what holds it as `this`, whatever
// assertion is around it: a built-in one reads it.
type Slices = { slice: (start?: number, end?: number) => string };
function cut<S extends Slices>(s: S, ...ends: [number?, number?]): string {
  return s.slice!(...ends);
}
function main(): number {
  const f: F = many;
  const short: [string, number?] = ["x"];
  const full: [string, number?] = ["x", 1];
  const one: [string] = ["x"];
  const none: [] = [];
  check(1, `${f(...short)} ${f(...full)} ${f(...one)} ${f("x", ...none)}`, "1 2 1 1");
  check(2, `${pass(many)} ${pass(many, 1)} ${pass(many, 1, 2)}`, "0 1 2");
  const g: G = many;
  const some: [number?] = [];
  check(3, `${g(...some)} ${g(1, ...some)} ${g(1, 2, ...some)}`, "0 1 2");
  // A tuple of required elements fills the parameters, whose call is bound
  // to them.
  const two: [string, number] = ["x", 2];
  check(4, `${f(...two)}`, "2");
  const fs: F[] = [many];
  check(5, `${fs[0]!(...short)}`, "1");
  check(6, `${f(...pair())} ${effects.join()}`, "1 pair");
  const text: (a: string, b?: number) => string = optional;
  check(7, `${text(...short)} ${text(...full)}`, "xundefined x1");
  const held: Slices = "hello";
  const from: [number?, number?] = [1];
  check(8, held.slice!(...from), "ello");
  check(9, (held.slice as (start?: number, end?: number) => string)(...from), "ello");
  check(10, (held.slice satisfies unknown)(...from), "ello");
  check(11, (held.slice)!(...from), "ello");
  check(12, `${held.slice!?.(...from)} ${cut("hello", 1, 3)}`, "ello el");
  const digits: { toFixed: (digits?: number) => string } = 1.25;
  check(13, digits["toFixed"]!(...([] as [number?])), "1");
  return failed;
}
