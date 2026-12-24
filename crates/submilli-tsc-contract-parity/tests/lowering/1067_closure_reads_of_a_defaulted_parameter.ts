// result: 7 7 573 173 anone znone anone 10
// A closure's read of a parameter with a default, past an assignment that
// stored `undefined` (PRF-030, O-194): the closure's fallback runs.
type Maybe = number | undefined;
function coalesced(p: Maybe = 0): number {
  const g = (): number => p ?? 7;
  p = undefined;
  return g();
}
function tested(p: Maybe = 5): number {
  const g = (): number => {
    if (p === undefined) {
      return 7;
    }
    return p;
  };
  const before = g();
  p = undefined;
  const between = g();
  p = 3;
  return before * 100 + between * 10 + g();
}
function own(p: string | undefined = "a"): string {
  const g = (): string => {
    const r = p ?? "none";
    p = undefined;
    return r;
  };
  return g() + g();
}
function defined(p: Maybe = 5): number {
  const g = (): number => p + 1;
  p = 8;
  p += 1;
  return g();
}
function main(): string {
  return `${coalesced()} ${coalesced(4)} ${tested()} ${tested(1)} ${own()} ${own("z")} ${own(undefined)} ${defined()}`;
}
