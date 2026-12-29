// result: 8 / TypeError: type mismatch: expected number, got function / TypeError: type mismatch: expected number, got function
// [`1315`]'s read by an element access: a method of the array's own, at the
// type of the index signature, throws a `TypeError` that names the function
// (row `index-signature-method-read`, O-378).
type X = number[] & { [k: string]: number };
function at(x: X, k: string): string {
  try {
    return String(x[k]);
  } catch (error) {
    return String(error);
  }
}
function main(): string {
  const none: { [k: string]: number } = {};
  const x: X = Object.assign([7, 8], none);
  return [at(x, "1"), at(x, "push"), at(x, "toString")].join(" / ");
}
