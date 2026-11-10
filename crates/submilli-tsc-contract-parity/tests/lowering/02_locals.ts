// result: 42
function main(): number {
  let a = 40;
  const b = 2;
  let c: number = a + b;
  const d: number = c;
  return d;
}
