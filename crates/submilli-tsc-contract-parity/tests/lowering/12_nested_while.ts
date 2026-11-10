// result: 36
function main(): number {
  let total = 0;
  let row = 0;
  while (row < 3) {
    let column = 0;
    while (column < 4) {
      total = total + row + column;
      column = column + 1;
    }
    row = row + 1;
  }
  return total + 6;
}
