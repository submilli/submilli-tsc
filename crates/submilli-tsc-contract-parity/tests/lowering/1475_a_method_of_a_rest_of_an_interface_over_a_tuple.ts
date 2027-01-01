// result: 1+b
// A rest parameter of an interface over a tuple (I-1974, D-1849, INT-460),
// whose array method is called through the interface: the module loads since
// `submilli-engine` 0.6.9 (SUB-2390, I-204).
type Pair = [number, string];
interface Named extends Pair {}
function f(...x: Named): string {
  return x.join("+");
}
function main(): string {
  return f(1, "b");
}
