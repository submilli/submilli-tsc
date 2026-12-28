// result: 41 9 9 41 3 | 0 2 2 0 20
// A function's own local that holds a stored read, used where `undefined` has
// room: an `unknown` argument, a template's span, a string's `+` (I-729).
let G: number | undefined = 1;
const xs: number[] = [10, 20];
function show(v: unknown): number {
  return v === undefined ? 41 : 0;
}
function held(i: number): string {
  G = xs[i];
  let v;
  v = G;
  let w: number | undefined;
  w = G;
  const c = G;
  return [show(v), `${v}`.length, ("" + w).length, show(c), c ?? 3].join(" ");
}
function main(): string {
  return held(5) + " | " + held(1);
}
