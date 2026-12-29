// result: 1 boom / 2 / 3 4 boom / 5
// Functions declared in a catch clause that JavaScript takes (row
// `catch-block-function`, O-591): of another name than the variable's, beside
// no variable, and in a block or a function within.
function other(): string {
  try {
    throw new Error("boom");
  } catch (e) {
    function g(): number {
      return 1;
    }
    return `${g()} ${e instanceof Error ? e.message : ""}`;
  }
}
function none(): string {
  try {
    throw new Error("boom");
  } catch {
    function e(): number {
      return 2;
    }
    return String(e());
  }
}
function within(): string {
  try {
    throw new Error("boom");
  } catch (e) {
    let text = "";
    {
      function e(): number {
        return 3;
      }
      text += e();
    }
    const g = (): number => {
      function e(): number {
        return 4;
      }
      return e();
    };
    return `${text} ${g()} ${e instanceof Error ? e.message : ""}`;
  }
}
function after(): string {
  try {
    throw new Error("boom");
  } catch (e) {
    const g = function e(): number {
      return 5;
    };
    return String(g());
  }
}
function main(): string {
  return [other(), none(), within(), after()].join(" / ");
}
