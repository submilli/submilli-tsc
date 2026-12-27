// result: A1,Ax,A-1,a1
// `+` and a template of a value TypeScript reads as a string by a deferred
// type, `Uppercase<T>` or a conditional: the module did not load before
// PRF-034.
type Text<T> = T extends string ? T : never;
function plus<T extends string>(k: Uppercase<T>, n: number): string {
  return k + n;
}
function beside<T extends string>(k: Uppercase<T>): string {
  return k + "x";
}
function template<T extends string>(k: Uppercase<T>, n: number): string {
  return `${k}-${n}`;
}
function conditional<T>(k: Text<T>, n: number): string {
  return k + n;
}
function main(): string {
  return [
    plus<"a">("A", 1),
    beside<"a">("A"),
    template<"a">("A", 1),
    conditional<"a">("a", 1),
  ].join();
}
