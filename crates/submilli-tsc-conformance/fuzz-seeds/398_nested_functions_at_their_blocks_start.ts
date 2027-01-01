// result: 0
// A function a block declares exists from the block's start (CD-014,
// INT-040): called before a local it reads is declared, on a path that does
// not read it, it runs; its name read as a value before then is the
// function; it calls a later `const` closure that calls it back; a closure
// created before it calls it; it writes a later `let`; a function a
// closure's body declares reads a later local of that body; and a closure
// of a block at the top level reads a later local of the block.
let fromBlock = 0;
{
  const r = (): number => blockLate;
  const blockLate = 3;
  fromBlock = r();
}
function main(): number {
  const first = pick(false);
  function pick(use: boolean): number {
    return use ? value : 0;
  }
  const g = get;
  function get(): number {
    return value;
  }
  const value = 5;
  if (first !== 0 || pick(true) !== 5) return 1;
  if (g !== get || g() !== 5) return 2;
  function isEven(n: number): boolean {
    return n === 0 ? true : isOdd(n - 1);
  }
  const isOdd = (n: number): boolean => (n === 0 ? false : isEven(n - 1));
  if (!isEven(6) || isOdd(6)) return 3;
  const viaClosure = (): number => twice();
  function twice(): number {
    return base * 2;
  }
  const base = 4;
  if (viaClosure() !== 8) return 4;
  function store(v: number): void {
    stored = v;
  }
  let stored = 0;
  store(3);
  if (stored !== 3) return 5;
  const inClosure = (): number => {
    function inner(): number {
      return bodyLate + 1;
    }
    const bodyLate = 10;
    return inner();
  };
  if (inClosure() !== 11) return 6;
  if (fromBlock !== 3) return 7;
  return 0;
}
