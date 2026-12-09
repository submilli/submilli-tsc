// result: 0
// `try`, `catch` and `finally` (INT-056): the order they run in, a catch
// clause with a variable and with none, a `try` of a `finally` alone, a
// nested `try`, a rethrow, a `throw` in a catch clause, the errors the
// built-ins throw, a catch variable written, shadowing an outer name and
// captured by closures (annotated `unknown`, the variable written with a
// string: an unannotated one is an `Error`, row `catch-binding-error`,
// PRF-012), and a `try` at the top level.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
let top = "";
try {
  top += "t";
  throw new Error("top");
} catch (e) {
  top += "c";
} finally {
  top += "f";
}
function step(n: number): number {
  if (n > 1) {
    throw new Error("big");
  }
  return n;
}
function ordered(n: number): string {
  let out = "";
  try {
    out += step(1);
    out += step(n);
    out += "x";
  } catch (e) {
    out += "c";
  } finally {
    out += "f";
  }
  return out;
}
function unbound(): string {
  let out = "";
  try {
    out += "a";
    throw new TypeError("t");
  } catch {
    out += "b";
  }
  return out;
}
function finallyAlone(): string {
  let out = "";
  try {
    try {
      out += "1";
      throw new RangeError("r");
    } finally {
      out += "2";
    }
  } catch (e) {
    out += String(e);
  }
  return out;
}
function rethrown(): string {
  let out = "";
  try {
    try {
      throw new Error("inner");
    } catch (e) {
      out += "i";
      throw e;
    } finally {
      out += "f";
    }
  } catch (e) {
    out += String(e);
  }
  return out;
}
function replaced(): string {
  let out = "";
  try {
    try {
      throw new Error("first");
    } catch (e) {
      throw new Error("second");
    }
  } catch (e) {
    out = String(e);
  }
  return out;
}
function builtIns(): string {
  let out = "";
  try {
    JSON.parse("{");
  } catch (e) {
    out += String(e).slice(0, 11) + ";";
  }
  try {
    "x".repeat(-1);
  } catch (e) {
    out += String(e).slice(0, 10) + ";";
  }
  try {
    BigInt(1.5);
  } catch (e) {
    out += String(e).slice(0, 10) + ";";
  }
  return out;
}
function written(): string {
  let r = "";
  try {
    throw new Error("in");
  } catch (e: unknown) {
    e = "s";
    r += typeof e;
  }
  return r;
}
function shadowed(): string {
  const e = "outer";
  let r = "";
  try {
    throw new Error("in");
  } catch (e) {
    r += String(e);
  }
  return r + e;
}
function captured(): string {
  const fs: (() => string)[] = [];
  for (let i = 0; i < 2; i++) {
    try {
      throw new Error("e" + i);
    } catch (e: unknown) {
      fs.push(() => String(e));
      if (i === 1) {
        e = "changed";
      }
    }
  }
  return fs[0]() + "," + fs[1]();
}
function same(x: Error): boolean {
  try {
    throw x;
  } catch (e) {
    return e === x;
  }
}
function main(): number {
  check(top === "tcf", 1);
  check(ordered(1) === "11xf", 2);
  check(ordered(2) === "1cf", 3);
  check(unbound() === "ab", 4);
  check(finallyAlone() === "12RangeError: r", 5);
  check(rethrown() === "ifError: inner", 6);
  check(replaced() === "Error: second", 7);
  check(builtIns() === "SyntaxError;RangeError;RangeError;", 8);
  check(written() === "string", 9);
  check(shadowed() === "Error: inouter", 10);
  check(captured() === "Error: e0,changed", 11);
  check(same(new Error("x")), 12);
  return failed;
}
