// result: 2 boom / 3 / 4 5 6 boom / 7
// Variables declared in a catch clause that JavaScript takes (row
// `catch-block-declaration`, O-653): of another name than the variable's,
// beside no variable, in a block, a loop or a function within, and in the
// blocks beside the clause's.
function message(e: unknown): string {
  return e instanceof Error ? e.message : "";
}
function other(): string {
  try {
    throw new Error("boom");
  } catch (e: unknown) {
    const { e: f } = { e: 2 };
    return `${f} ${message(e)}`;
  }
}
function none(): string {
  try {
    throw new Error("boom");
  } catch {
    let e = 2;
    e += 1;
    return String(e);
  }
}
function within(): string {
  try {
    throw new Error("boom");
  } catch (e: unknown) {
    let text = "";
    {
      const e = 4;
      text += e;
    }
    for (const e of [5]) {
      text += ` ${e}`;
    }
    const g = (): number => {
      const e = 6;
      return e;
    };
    return `${text} ${g()} ${message(e)}`;
  }
}
function beside(): string {
  let text = "";
  try {
    const e = 7;
    text += e;
    throw new Error("boom");
  } catch (e: unknown) {
    return text;
  } finally {
    const e = 8;
    text += e;
  }
}
function main(): string {
  return [other(), none(), within(), beside()].join(" / ");
}
