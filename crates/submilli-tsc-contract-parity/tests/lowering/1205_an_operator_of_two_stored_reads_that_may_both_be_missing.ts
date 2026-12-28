// result: none none 2 3 4 none 6 | 1 1 1 1 1 1 1 | 20 20 20 20 20 20 6
// Two reads that may find no value, each stored into a module-level binding: a
// `??` or a `||` of them is `undefined` where both are, though TypeScript, which
// types the left one with no `undefined`, types the operator so too. What it
// infers from the operator holds it, an optional chain's value among them.
interface Box {
  k: number;
}
let G: Box | undefined = undefined;
let H: Box | undefined = undefined;
let N: number | undefined = undefined;
const boxes: Box[] = [{ k: 1 }, { k: 20 }];
function id<T>(x: T): T {
  return x;
}
function show(v: Box | undefined): string {
  return v === undefined ? "none" : String(v.k);
}

function forms(i: number, j: number): string {
  G = boxes[i];
  H = boxes[j];
  N = [7, 20][i];
  const { a } = { a: G ?? H };
  return [
    show(id(G ?? H)),
    show([G || H][0]),
    id(G ?? H)?.k ?? 2,
    a?.k ?? 3,
    (() => (G satisfies Box | undefined) ?? H)()?.k ?? 4,
    show(new Map([["k", G ?? H]]).get("k")),
    id(G?.k ?? N) ?? 6,
  ].join(" ");
}
function main(): string {
  return [forms(5, 6), forms(0, 6), forms(6, 1)].join(" | ");
}
