// A call before the test of `b.v`, none between the test and the read:
// the narrowing holds (the other side of row `path-narrowing-across-calls`,
// which the checker builds since PRF-025).
type Box = {
  v: number | null;
};
function clear(b: Box): void {
  b.v = null;
}
function f(b: Box): number {
  clear(b);
  if (b.v !== null) {
    return (b.v ?? 9) + 0;
  }
  b.v = 3;
  if (b.v !== null) {
    return b.v + 1;
  }
  return 0;
}
function main(): string {
  return String(f({ v: 5 }));
}
