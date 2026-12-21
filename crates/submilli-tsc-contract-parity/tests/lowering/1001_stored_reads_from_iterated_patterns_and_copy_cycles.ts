// result: 0
// A rest's nested pattern, a `for…of` declaration's pattern and an array
// pattern over a set store a missing element into a place TypeScript
// narrows (I-718, I-720, I-722); locals that copy each other in a loop
// are decided together, a value checked before the loop present after
// it (I-717) (INT-145).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
let G: number | undefined = 0;
let G_declaredRest: number | undefined = 0;
let G_forOf: number | undefined = 0;
let G_forOfMember: number | undefined = 0;
let G_fromSet: number | undefined = 0;
let G_swapped: number | undefined = 0;
function rest(xs: number[]): number {
  [...[G]] = xs;
  return G ?? 9;
}
function declaredRest(xs: number[]): number {
  const [...[a]] = xs;
  G_declaredRest = a;
  return G_declaredRest ?? 22;
}
function forOf(xss: number[][]): number {
  for (const [v] of xss) {
    G_forOf = v;
    return G_forOf ?? 10;
  }
  return 0;
}
function forOfMember(xss: number[][]): number {
  for (const { length: n, 0: v } of xss) {
    G_forOfMember = v;
    return (G_forOfMember ?? 23) + n;
  }
  return 0;
}
function fromSet(xs: number[]): number {
  const ss = new Set<number[]>([xs]);
  [[G_fromSet]] = ss;
  return G_fromSet ?? 12;
}
function swapped(ys: number[]): number {
  let a = ys[0];
  let b = ys[1];
  if (a === undefined || b === undefined) {
    return 0;
  }
  for (let i = 0; i < 3; i++) {
    const t = a;
    a = b;
    b = t;
  }
  G_swapped = a;
  return G_swapped + 1;
}
function main(): number {
  check(rest([]) === 9, 1);
  check(rest([4]) === 4, 2);
  check(declaredRest([]) === 22, 3);
  check(forOf([[]]) === 10, 4);
  check(forOf([[5]]) === 5, 5);
  check(forOfMember([[]]) === 23, 6);
  check(fromSet([]) === 12, 7);
  check(fromSet([6]) === 6, 10);
  check(declaredRest([7]) === 7, 11);
  check(forOfMember([[8]]) === 9, 12);
  check(swapped([1, 2]) === 3, 8);
  check(swapped([]) === 0, 9);
  return failed;
}
