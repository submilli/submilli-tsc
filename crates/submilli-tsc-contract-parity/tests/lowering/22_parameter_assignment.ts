// result: 8
function countdown(n: number): number {
  let steps = 0;
  while (n > 0) {
    n = n - 2
    ;
    steps = steps + 1;
  }
  return steps * 2;
}
function main(): number {
  return countdown(7);
}
