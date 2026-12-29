// DIA-004 own fixture (P-0374, P-0376, P-0383): operators of operands of
// other kinds than theirs.
function before(a: string | number, b: string | number): boolean {
  return a < b;
}
function sum(count: number, big: bigint): number {
  return count + big;
}
function negate(text: string): number {
  return -text;
}
