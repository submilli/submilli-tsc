// result: 0
// A closure reads and writes a local of its block declared after the
// closure is created (CD-014, INT-040): two closures that call each other,
// a closure over a later `const`, a `let` closure that calls itself, a
// write, a compound write and an update of a later `let`, a later local of
// an outer block read from a closure of an inner block and from a closure
// in a closure, a later local that shadows an outer one of its name, a
// closure called before the declaration on a path that does not read the
// local, and a fresh local in each pass of a loop.
function main(): number {
  const even = (n: number): boolean => (n === 0 ? true : odd(n - 1));
  const odd = (n: number): boolean => (n === 0 ? false : even(n - 1));
  if (!even(4) || odd(4) || !odd(7)) return 1;
  const read = (): number => late;
  const late = 7;
  if (read() !== 7) return 2;
  let fib = (n: number): number => (n < 2 ? n : fib(n - 1) + fib(n - 2));
  if (fib(10) !== 55) return 3;
  const set = (v: number): void => {
    count = v;
  };
  const add = (v: number): void => {
    count += v;
  };
  const bump = (): number => count++;
  let count = 1;
  set(5);
  add(2);
  if (bump() !== 7 || count !== 8) return 4;
  const shadowed = 1;
  {
    const get = (): number => shadowed;
    const shadowed = 2;
    if (get() !== 2) return 5;
  }
  let fromInner = (): number => 0;
  {
    fromInner = (): number => outer * 2;
  }
  const outer = 21;
  if (fromInner() !== 42) return 6;
  const maker = (): (() => number) => () => deep + 1;
  const deep = 9;
  if (maker()() !== 10) return 7;
  const pick = (use: boolean): number => (use ? later : 0);
  const early = pick(false);
  const later = 5;
  if (early + pick(true) !== 5) return 8;
  const readers: (() => number)[] = [];
  let i = 0;
  while (i < 3) {
    readers.push(() => value);
    const value = i * 10;
    i++;
  }
  if (readers[0]() + readers[1]() + readers[2]() !== 30) return 9;
  return 0;
}
