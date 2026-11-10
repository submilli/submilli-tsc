// result: 3
let count = 0;
function bump(): void {
  count = count + 1;
}
function main(): number {
  bump();
  bump();
  bump();
  return count;
}
