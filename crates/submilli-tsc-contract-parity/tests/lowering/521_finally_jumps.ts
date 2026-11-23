// result: 0
// The jumps out of a `try` (INT-056): `return`, `break` and `continue`
// through a `finally`, which runs on every way out; a `return` of a value
// read before its `finally` runs; a `finally` whose `return`, `break` or
// `throw` replaces the way out; nested `finally`s, in order; in loops of
// each kind, in a `switch` and in a closure.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
let log = "";
function returned(): number {
  try {
    return 1;
  } finally {
    log += "r";
  }
}
function readFirst(): number {
  let x = 1;
  try {
    return x;
  } finally {
    x = 2;
  }
}
function replacedThrow(): number {
  try {
    throw new Error("a");
  } finally {
    return 7;
  }
}
function replacedReturn(): number {
  try {
    return 1;
  } finally {
    return 2;
  }
}
function loops(): string {
  let out = "";
  for (let i = 0; i < 4; i++) {
    try {
      if (i === 1) {
        continue;
      }
      if (i === 3) {
        break;
      }
      out += i;
    } finally {
      out += "f";
    }
  }
  const xs = [1, 2, 3, 4];
  for (const x of xs) {
    try {
      if (x === 2) continue;
      if (x === 4) break;
      out += x;
    } catch (e) {
      out += "c";
    } finally {
      out += "g";
    }
  }
  let j = 0;
  while (true) {
    try {
      j++;
      if (j > 2) {
        break;
      }
    } finally {
      out += "w";
    }
  }
  let k = 0;
  do {
    try {
      k++;
      switch (k) {
        case 1:
          continue;
        case 2:
          break;
        default:
          throw new Error("three");
      }
      out += "s" + k;
    } catch (e) {
      out += "e";
      break;
    } finally {
      out += "F";
    }
  } while (k < 10);
  return out;
}
function breakInFinally(): string {
  let out = "";
  for (let i = 0; i < 3; i++) {
    try {
      throw new Error("lost");
    } finally {
      out += i;
      break;
    }
  }
  return out;
}
function nested(): string {
  let out = "";
  function inner(): number {
    try {
      try {
        return 1;
      } finally {
        out += "a";
      }
    } finally {
      out += "b";
    }
  }
  const r = inner();
  out += r;
  return out;
}
function throwInFinally(): string {
  try {
    try {
      throw new Error("a");
    } finally {
      throw new Error("b");
    }
  } catch (e) {
    return String(e);
  }
}
function main(): number {
  check(returned() === 1 && log === "r", 1);
  check(readFirst() === 1, 2);
  check(replacedThrow() === 7, 3);
  check(replacedReturn() === 2, 4);
  check(loops() === "0ff2ff1gg3ggwwwFs2FeF", 5);
  check(breakInFinally() === "0", 6);
  check(nested() === "ab1", 7);
  check(throwInFinally() === "Error: b", 8);
  const viaClosure = (): string => {
    try {
      return "x";
    } finally {
      log += "c";
    }
  };
  check(viaClosure() === "x" && log === "rc", 9);
  return failed;
}
