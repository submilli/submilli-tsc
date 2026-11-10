// result: 15
function triple(n: number): number {
  return n * 3;
}
const apply = triple;
function main(): number {
  return apply(5);
}
