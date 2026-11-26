// result: 0
// A default that reads an earlier name of its pattern, whose initializer
// is a generic call (INT-073, I-301): TypeScript checks the default while
// the name's type waits for the initializer, and reads it as `any` there;
// the read is the plain read of the name's slot. In an array pattern, an
// object pattern and a parameter's pattern.
function id<T>(x: T): T { return x; }
function param([s, t = id(s)]: string[]): string { return `${t}`; }
function main(): number {
  const [s, t = id(s)] = id(["x"]);
  if (`${t}` !== "x") return 1;
  const [a, b = id(a)] = id(["p", "q"]);
  if (`${b}` !== "q") return 2;
  const { k, l = id(k) } = id({ k: 5 } as { k: number; l?: number });
  if (`${l}` !== "5") return 3;
  if (param(["y"]) !== "y") return 4;
  return 0;
}
