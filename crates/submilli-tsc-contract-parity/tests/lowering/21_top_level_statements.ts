// result: 9
let n = 0;
while (n < 5) {
  n = n + 2;
}
if (n > 5) {
  n = n + 3;
} else {
  n = 0;
}
function main(): number {
  return n;
}
