// result: 7
// console: checked
function double(n: number): number {
  return n * 2;
}
function main(): number {
  assert(double(2) === 4);
  assert(double(3) === 6, "double of three");
  const ok = double(0) === 0;
  assert(ok, "double of zero");
  console.log("checked");
  return 7;
}
