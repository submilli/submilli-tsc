// result: 0
// Closures of the top level (INT-021): one that reads a global declared
// after it, one that calls itself through its global, a nested function
// and a local of a block at the top level, a closure a global holds
// called from a function, and a global declared after a type of its name.
const later = (): number => late + 1;
let late = 1;
const fact = (n: number): number => (n <= 1 ? 1 : n * fact(n - 1));
let fromBlock = 0;
{
  const y = 2;
  const h = (): number => y + 1;
  function k(): number {
    return h() + y;
  }
  fromBlock = k();
}
let passes = 0;
let i = 0;
while (i < 3) {
  const step = i + 1;
  passes = passes + step;
  i = i + 1;
}
const made = later();
interface Config {
  n: number;
}
const readConfig = (): number => Config.n;
const Config = { n: 7 };
function main(): number {
  if (made !== 2) return 1;
  late = 5;
  if (later() !== 6) return 2;
  if (fact(4) !== 24) return 3;
  if (fromBlock !== 5) return 4;
  if (passes !== 6) return 5;
  if (readConfig() !== 7) return 6;
  return 0;
}
