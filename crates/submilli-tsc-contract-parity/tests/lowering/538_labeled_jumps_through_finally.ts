// result: 0
// Jumps that leave a `try` through its `finally` on their way to their
// target (INT-058): the `finally` runs before the jump goes on, in order
// from the innermost; a `finally` that ends by a jump, a `return` or a
// throw of its own replaces the pending jump, as JavaScript discards it;
// a jump from a catch clause and from a `finally`; a pending jump through
// a `finally` that runs a loop of its own.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function ordered(): string {
  let out = "";
  outer: for (let i = 0; i < 3; i++) {
    try {
      try {
        for (const x of [1, 2]) {
          if (i === 1) continue outer;
          if (i === 2) break outer;
          out += "" + i + x;
        }
      } finally {
        out += "a";
      }
    } finally {
      out += "b";
    }
    out += ";";
  }
  return out;
}
function replacedByContinue(): string {
  let out = "";
  let n = 0;
  outer: for (let i = 0; i < 2; i++) {
    for (let j = 0; j < 3; j++) {
      n++;
      if (n > 20) {
        return "runaway";
      }
      try {
        if (j === 1) break outer;
        out += "" + i + j;
      } finally {
        if (j === 1) continue;
      }
    }
    out += "|";
  }
  return out;
}
function replacedByBreak(): string {
  let out = "";
  outer: for (let i = 0; i < 3; i++) {
    inner: {
      for (const x of [1, 2, 3]) {
        try {
          if (x === 2) continue outer;
          out += "" + i + x;
        } finally {
          if (x === 2 && i === 1) break inner;
        }
      }
    }
    out += "!";
  }
  return out;
}
function replacedByReturn(n: number): string {
  let out = "";
  outer: for (let i = 0; i < 3; i++) {
    for (const x of [1, 2]) {
      try {
        if (x === 1) break outer;
      } finally {
        if (n === 0) {
          return out + "R";
        }
        out += "f";
      }
    }
  }
  return out + "E";
}
function replacedByThrow(): string {
  let out = "";
  outer: for (let i = 0; i < 3; i++) {
    try {
      for (const x of [1, 2]) {
        try {
          if (x === 1) break outer;
        } finally {
          if (i === 0) throw new Error("e" + i);
        }
      }
    } catch (e) {
      out += "c" + i;
    }
    for (const y of [5, 6]) {
      out += y;
    }
    out += ";";
  }
  return out;
}
function fromCatch(): string {
  let out = "";
  outer: for (let i = 0; i < 3; i++) {
    for (const x of [1, 2]) {
      try {
        if (x === 2) throw new Error("x");
        out += "" + i + x;
      } catch (e) {
        if (i === 1) break outer;
        continue outer;
      } finally {
        out += "f";
      }
    }
  }
  return out;
}
function fromFinally(): string {
  let out = "";
  outer: for (let i = 0; i < 3; i++) {
    for (const x of [1, 2]) {
      try {
        out += "" + i + x;
      } finally {
        if (x === 1) continue outer;
      }
    }
  }
  return out;
}
function loopInFinally(): string {
  let out = "";
  outer: for (let i = 0; i < 2; i++) {
    for (const x of [1, 2]) {
      try {
        if (x === 1) break outer;
      } finally {
        for (const y of [7, 8]) {
          if (y === 8) break;
          out += y;
        }
        out += "f";
      }
    }
  }
  return out;
}
function returned(): number {
  let t = 0;
  outer: for (const x of [1, 2, 3]) {
    try {
      for (const y of [1, 2]) {
        if (x === 2) break outer;
        t += y;
      }
    } finally {
      t += 100;
    }
  }
  return t;
}
function main(): number {
  check(ordered() === "0102ab;abab", 1);
  check(replacedByContinue() === "0002|1012|", 2);
  check(replacedByBreak() === "0111!21", 3);
  check(replacedByReturn(0) + "|" + replacedByReturn(1) === "R|fE", 4);
  check(replacedByThrow() === "c056;", 5);
  check(fromCatch() === "01ff11ff", 6);
  check(fromFinally() === "011121", 7);
  check(loopInFinally() === "7f", 8);
  check(returned() === 203, 9);
  return failed;
}
