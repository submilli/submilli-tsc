// result: 0
// A logical and a compound assignment of a property written by name onto
// an array (`x.extra` of a `number[] & { extra?: number }`, an
// intersection's object part; INT-034): JavaScript adds it as the array's
// own property and reads it back. The back end at the pin throws at the
// write (`TypeError: Cannot set property 'extra' of a built-in value`,
// SUB-2357, row `built-in-expando-property`; until `00c48549` it stopped
// before, at the read by name, with `cast failure`, SUB-2341's form).
function ext(x: number[] & { extra?: number }): number {
  x.extra ??= 5;
  x.extra += 1;
  return x.extra;
}
function main(): number {
  const x: number[] & { extra?: number } = [1, 2];
  return ext(x) - 6;
}
