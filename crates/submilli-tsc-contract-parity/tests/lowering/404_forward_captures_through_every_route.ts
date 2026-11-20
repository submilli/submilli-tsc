// result: 0
// A closure's use of a later local through the routes a read and a write
// take (CD-014, INT-040): a read the closure narrows, a local of an alias
// type, a nested function called from a parameter's default, a closure an
// object holds, a local assigned again after its declaration, a local that
// shadows a global of its name, a prefix update, a logical assignment, a
// nested function of a loop's body, a local of a type parameter's type, a
// compound write of a string, a write from a closure in a closure, and a
// closure and a nested function of an inner block that call each other.
type N = number;
const x = 10;
function id<T>(t: T): T {
  const g = (): T => v;
  const v = t;
  return g();
}
function none(): number | undefined {
  return undefined;
}
function main(): number {
  const narrow = (): number => (typeof u === "string" ? u.length : u);
  const u: string | number = "abc";
  if (narrow() !== 3) return 1;
  const aliased = (): N => n + 1;
  const n: N = 4;
  if (aliased() !== 5) return 2;
  function g(a: number = h()): number {
    return a;
  }
  function h(): number {
    return k;
  }
  const k = 3;
  if (g() !== 3) return 3;
  const o = { get: (): number => held };
  const held = 2;
  if (o.get() !== 2) return 4;
  const reread = (): number => again;
  let again = 1;
  again = 5;
  if (reread() !== 5) return 5;
  const shadow = (): number => x;
  const x = 2;
  if (shadow() !== 2) return 6;
  const bump = (): number => ++count;
  let count = 0;
  bump();
  if (count + bump() !== 3) return 7;
  const fill = (): void => {
    maybe ??= 3;
  };
  let maybe: number | undefined = none();
  fill();
  if ((maybe ?? 0) !== 3) return 8;
  let total = 0;
  let i = 0;
  while (i < 3) {
    function add(): void {
      total += step;
    }
    const step = i;
    add();
    i++;
  }
  if (total !== 3) return 9;
  if (id(7) !== 7) return 10;
  const append = (s: string): void => {
    acc += s;
  };
  let acc = "";
  append("a");
  append("b");
  if (acc !== "ab") return 11;
  const outer = (): (() => void) => () => {
    doubled = doubled * 2;
  };
  let doubled = 4;
  outer()();
  if (doubled !== 8) return 12;
  let r = 0;
  {
    const ping = (m: number): number => (m <= 0 ? 0 : 1 + pong(m - 1));
    function pong(m: number): number {
      return m <= 0 ? 0 : 10 + ping(m - 1);
    }
    r = ping(3);
  }
  if (r !== 12) return 13;
  return 0;
}
