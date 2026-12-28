// result: 2 3 4 5 6 7 8 9 11 12 [null] {} | 20 20 20 20 20 20 20 20 20 20 [20] {"G":20}
// A read that may find no value stored into a module-level binding, and what
// TypeScript infers the type of from a later read of it: a type argument, a
// literal and a spread of one, a rest argument, a parameter of a function called
// where it is written, a pattern's element and its default, a closure's and a
// function's result, a member of an `unknown` argument (I-724).
let G: number | undefined = 1;
let H: number | undefined = 1;
const xs: number[] = [10, 20];
function id<T>(x: T): T {
  return x;
}
function first<T>(...values: T[]): T | undefined {
  return values[0];
}
function show(v: unknown): string {
  return v === undefined ? "none" : String(v);
}

function forms(i: number): string {
  G = xs[i];
  const [a] = [G];
  const { b = G } = {} as { b?: number };
  const captured = G;
  const closure = () => captured;
  function declared() {
    return captured;
  }
  return [
    id(G) ?? 2,
    [...[G]][0] ?? 3,
    { ...{ a: G } }.a ?? 4,
    first(...[G]) ?? 5,
    ((x) => x)(G) ?? 6,
    ([G] as const)[0] ?? 7,
    a ?? 8,
    b ?? 9,
    closure() ?? 11,
    declared() ?? 12,
    JSON.stringify([G]),
    JSON.stringify({ G }),
  ].join(" ");
}
function main(): string {
  return forms(5) + " | " + forms(1);
}
