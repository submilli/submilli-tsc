// result: 7
function add(a: number, b: number): number {
  return a + b;
}
function main(): number {
  const f = add;
  return f(3, 4);
}
