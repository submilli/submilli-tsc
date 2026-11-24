// result: 0
// The narrowing of and by optional chains (INT-062): a test of a chain
// narrows the value before it (`o?.p !== undefined` proves `o` present),
// a chain's step reads a path the flow walk narrowed, and a discriminant
// read through `?.` narrows its union.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface Item {
  p?: number;
  q: string | number;
}
type Shape = { kind: "circle"; r: number } | { kind: "square"; side: number };
function present(o: Item | undefined): number {
  if (o?.p !== undefined) {
    return o.p + 1;
  }
  return 0;
}
function step(o: Item | undefined): number {
  if (o !== undefined && typeof o.q === "number") {
    return o?.q + 1;
  }
  return -1;
}
function area(s: Shape | undefined): number {
  if (s?.kind === "circle") {
    return s.r * 2;
  }
  if (s?.kind === "square") {
    return s.side;
  }
  return 0;
}
function typed(o: Item | undefined): number {
  if (typeof o?.p === "number") {
    return o.p;
  }
  return -2;
}
function main(): number {
  check(present({ p: 2, q: "a" }) === 3, 1);
  check(present({ q: "a" }) === 0, 2);
  check(present(undefined) === 0, 3);
  check(step({ q: 4 }) === 5, 4);
  check(step({ q: "x" }) === -1, 5);
  check(area({ kind: "circle", r: 3 }) === 6, 6);
  check(area({ kind: "square", side: 4 }) === 4, 7);
  check(area(undefined) === 0, 8);
  check(typed({ p: 7, q: 1 }) === 7, 9);
  check(typed(undefined) === -2, 10);
  return failed;
}
