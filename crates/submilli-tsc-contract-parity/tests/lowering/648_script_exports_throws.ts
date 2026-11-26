// throws: RangeError: bad 3
// console: 2
// A failing run through exported declarations (INT-025): the exported
// function throws after the exported global it wrote.
export let seen = 0;
export function step(n: number): number {
  seen = seen + 1;
  if (n > 2) {
    throw new RangeError("bad " + String(n));
  }
  return n;
}
function main(): number {
  step(1);
  step(2);
  console.log(String(seen));
  return step(3);
}
