// result: 0
// What follows a check whose value TypeScript has as always there, where the
// read finds none (row `missing-value`, INT-148): each as JavaScript, with the
// value missing and present. A conditional and a comma of reads narrowed to
// `never` (I-726), a `switch` with no `default` (I-727), a clause's `let` (I-728),
// a held discriminant (I-731), a `?.` of a defaulted parameter and of a local
// that holds the read (I-733, I-734), an operand that reads an element of a
// `never` (I-920), a condition of the type `unknown` and an operand the operator
// leaves out (I-921), a `?.` past a step of a type parameter's type (I-1615).
let failures = 0;
function check(got: unknown, expected: string, what: string): void {
  if (String(got) !== expected) {
    console.log(what, String(got));
    failures++;
  }
}
let G: number | undefined = 0;
const full = [0, 1, 2, 3, 4, 5];

function conditional(xs: number[], c: boolean): number {
  if (xs[5] === undefined) {
    return (c ? xs[5] : xs[5]) ?? 9;
  }
  return xs[5];
}
function conditionalOfLocal(xs: number[]): number {
  const k = xs[5];
  if (k === undefined) {
    return (xs.length ? k : k) ?? 9;
  }
  return k;
}
function conditionalOfStored(xs: number[], c: boolean): number {
  G = xs[5];
  if (xs[5] === undefined) {
    return (c ? xs[5] : G) ?? 9;
  }
  return 1;
}
function comma(xs: number[]): string {
  if (xs[5] === undefined) {
    return String((xs.push(1), xs.pop(), xs[5]) ?? 9) + typeof (xs.length ? xs[5] : xs[5]);
  }
  return "there";
}

function narrowedSwitch(xs: number[]): number {
  G = xs[5];
  if (G === undefined) {
    switch (G) {
      case 1:
        return 1;
    }
  }
  return 7;
}
function noDefault(xs: number[]): number {
  G = xs[5];
  switch (G) {
    case 5:
      return 1;
    case 2:
      return 2;
  }
  return 7;
}
function noDefaultHeld(xs: number[], k: number): number {
  G = xs[5];
  switch (G) {
    case k:
      return 1;
  }
  return 7;
}
function narrowedCast(xs: number[]): number {
  G = xs[5];
  if (G === undefined) {
    switch (G as number | string) {
      case undefined:
        return 1;
    }
  }
  return 7;
}

function clause(xs: number[], k: number): string {
  switch (k) {
    case 0:
      let v;
      v = xs[5];
      return String(v ?? 22);
    case 1:
      v = 2;
      return String(v);
  }
  return "past";
}
function clauseOfStored(xs: number[], k: number): string {
  G = xs[5];
  switch (k) {
    case 0:
      let v;
      v = G;
      return String(v ?? 22);
    default:
      v = G;
      return String(v === undefined);
  }
}

function discriminant(xs: number[], k: number): number {
  switch (xs[5]) {
    case k:
      return 1;
    default:
      return 2;
  }
}
function heldDiscriminant(xs: number[], k: number): number {
  const v = xs[5];
  switch (v) {
    case k:
      return 1;
  }
  return 2;
}

const rows: number[][] = [[1]];
function defaulted(p: number[] | undefined = rows[5]): string {
  return String(p?.[0]);
}
const arrow: (p?: number[]) => string = (p = rows[5]) => String(p?.[0]);
function held(ns: number[]): string {
  const a = ns[5];
  return String(a?.toFixed(1)) + `${a?.toFixed(0)}` + typeof a?.toFixed(0);
}

function elementOfNever(): number {
  const xs = [1];
  const y = xs ?? xs[0];
  const z = xs ?? xs?.[0];
  return y.length + z.length;
}

function unknownCondition(xs: number[], c: boolean, u: unknown): string {
  const parts = [
    (c ? xs[5] : u) ? "a" : "b",
    (u ?? xs[5]) ? "a" : "b",
    (u || xs[5]) ? "a" : "b",
    (xs.length, c ? xs[5] : u) ? "a" : "b",
    String(!(c ? xs[5] : u)),
  ];
  return parts.join("");
}
type Item = { n: string };
interface SameItem {
  n: string;
}
function leftOut(texts: Record<string, string>, items: Item[], keys: ("a" | "b")[]): string {
  const off = items.length === 0;
  return [
    String((texts["q"] as number | string) ?? true),
    String((texts["q"] as number | string) ?? undefined),
    JSON.stringify((items[0] as SameItem) ?? 5),
    JSON.stringify((items[0] as SameItem) || !off),
    JSON.stringify((items[0] as Readonly<Item>) ?? 5),
    String((keys[0] as "b" | "a") ?? 3),
  ].join(" ");
}

interface X {
  x: number;
}
function step<T extends X | undefined>(o: { v: T } | undefined): number | undefined {
  return o?.v?.x;
}
function elementStep<T extends X | undefined>(vs: { v: T }[], i: number): number | undefined {
  return vs[i]?.v?.x;
}
function calledStep<T extends (() => number) | undefined>(vs: { v: T }[]): number | undefined {
  return vs[0]?.v?.();
}

function main(): number {
  check([conditional([], true), conditional([], false), conditional(full, true)], "9,9,5", "a conditional");
  check([conditionalOfLocal([]), conditionalOfLocal([1]), conditionalOfLocal(full)], "9,9,5", "a conditional of a local");
  check([conditionalOfStored([], true), conditionalOfStored([], false), conditionalOfStored(full, true)], "9,9,1", "a conditional of a stored read");
  check([comma([]), comma(full)], "9undefined,there", "a comma");
  check([narrowedSwitch([]), narrowedSwitch(full)], "7,7", "a narrowed `switch`");
  check([noDefault([]), noDefault(full)], "7,1", "a `switch` with no `default`");
  check([noDefaultHeld([], 5), noDefaultHeld(full, 5)], "7,1", "one of a label that is no literal");
  check([narrowedCast([]), narrowedCast(full)], "1,7", "a cast discriminant");
  check([clause([], 0), clause(full, 0), clause([], 2)], "22,5,past", "a clause's `let`");
  check([clauseOfStored([], 0), clauseOfStored(full, 0)], "22,5", "a clause's `let` of a stored read");
  check([discriminant([], 5), discriminant(full, 5), heldDiscriminant([], 5), heldDiscriminant(full, 5)], "2,1,2,1", "a held discriminant");
  check([defaulted(), defaulted([3]), arrow(), arrow([3])], "undefined,3,undefined,3", "a defaulted parameter");
  check([held([]), held(full)], "undefinedundefinedundefined,5.05string", "a holding local");
  check(elementOfNever(), "2", "an element of a `never`");
  check([unknownCondition([], true, undefined), unknownCondition(full, true, undefined), unknownCondition([], false, 1)], "bbbbtrue,aaaafalse,aaaafalse", "a condition of `unknown`");
  check([leftOut({}, [], []), leftOut({ q: "t" }, [{ n: "i" }], ["a"])], 'true undefined 5 false 5 3,t t {"n":"i"} {"n":"i"} {"n":"i"} a', "an operand left out");
  check([step<X | undefined>({ v: undefined }), step({ v: { x: 3 } }), step(undefined)], ",3,", "a step of a type parameter");
  check([elementStep<X | undefined>([{ v: undefined }], 0), elementStep([{ v: { x: 3 } }], 0), elementStep([], 0)], ",3,", "one of an element");
  check([calledStep<(() => number) | undefined>([{ v: undefined }]), calledStep([{ v: () => 3 }]), calledStep([])], ",3,", "a called one");
  return failures;
}
