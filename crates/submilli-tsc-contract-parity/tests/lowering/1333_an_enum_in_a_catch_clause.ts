// result: 1 / 2
// An `enum` of a catch clause's block by the name of the clause's variable
// (row `catch-block-enum`, O-677): TypeScript takes it, with a written type of
// the variable or none, and the block reads the `enum`.
function typed(): string {
  try {
    throw new Error("boom");
  } catch (e: unknown) {
    enum e {
      A = 1,
    }
    return String(e.A);
  }
}
function plain(): string {
  try {
    throw new Error("boom");
  } catch (e) {
    enum e {
      A = 2,
    }
    return String(e.A);
  }
}
function main(): string {
  return [typed(), plain()].join(" / ");
}
