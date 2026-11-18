// A `number[]` held at a union whose intersection's array part has its
// element type (`(number[] & { e?: number }) | string[]`): no cause, as
// the intersection holds it as `number[]` (`array-invariance` reads an
// intersection's array parts; the other member's elements differ).
function f(x: (number[] & { e?: number }) | string[]): number {
  return x.length;
}
function main(): number {
  const xs: number[] = [1, 2];
  xs.push(3);
  return f(xs);
}
