// result: 1 1 2
// A function of fewer parameters than the tuple of a rest it is cast to:
// JavaScript drops the arguments past its own. The back end's cast of a
// function takes the tuple for no required argument, so it throws for one that
// requires any (I-4291).
function main(): string {
  const o = { f: (a: number): string => `${a}`, g: (a: number, b: number = 4): string => `${b}` };
  return [
    (o.f as (...t: [number, number]) => string)(1, 2),
    (o.f as (...t: [number, number, number]) => string)(1, 2, 3),
    (o.g as (...t: [number, number, number]) => string)(1, 2, 3),
  ].join(" ");
}
