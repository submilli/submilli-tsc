// result: 0
// I-676 (INT-142, D-787): a generic function type's own type parameter keeps
// its source name where the script declares that name once (`A` of `Id`,
// `B` of `Chain`); an instance of the same declaration inside its own
// (`Chain<Chain<string>>`) is named afresh, so each parameter still names
// its own binder; the closures' `T`, declared thrice, are named afresh.
// (`isIdentity`'s guard is no test its body is, row `guard-false-branch`;
// the script reads its true branch.)
type Id = <A>(item: A) => A;
type Chain<U> = <B>(item: B, prior: U) => B;
function isIdentity(value: unknown): value is Id { return typeof value === "function"; }
function apply(f: Id, n: number): number { return f(n); }
function chain(c: Chain<Chain<string>>, inner: Chain<string>): number { return c(7, inner); }
function main(): number {
  let failures = 0;
  const id: unknown = <T>(item: T): T => item;
  const kept = isIdentity(id) && id("x") === "x";
  if (!kept) failures++;
  if (apply(<T>(item: T): T => item, 4) !== 4) failures++;
  const inner: Chain<string> = <T>(item: T, prior: string): T => item;
  if (chain(<T>(item: T, prior: Chain<string>): T => item, inner) !== 7) failures++;
  return failures;
}
