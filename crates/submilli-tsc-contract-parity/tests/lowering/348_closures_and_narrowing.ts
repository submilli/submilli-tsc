// result: 0
// Reads the checker narrowed in a closure and around it, a `let` of a
// loop's body that each pass's closure captures, a nested function in an
// `if`'s block, and a closure that reads a `let` assigned after it
// (INT-021).
function pick(x: string | number | undefined): number {
  if (x === undefined) return -1;
  const read = (): number => (typeof x === "string" ? x.length : x);
  return read();
}
function later(v: string | null): () => number {
  const s = v ?? "dflt";
  return () => s.length;
}
function loop(): number {
  const fs: (() => number)[] = [];
  let i = 0;
  while (i < 3) {
    let j = i * 10;
    fs.push(() => {
      j = j + 1;
      return j;
    });
    i = i + 1;
  }
  return fs[0]() + fs[0]() + fs[1]() + fs[2]();
}
function cond(flag: boolean): number {
  const f = flag ? (): number => 1 : (): number => 2;
  if (flag) {
    function local(): number {
      return f() + 10;
    }
    return local();
  }
  return f();
}
function main(): number {
  if (pick("abc") !== 3 || pick(4) !== 4 || pick(undefined) !== -1) return 1;
  if (later(null)() !== 4 || later("ab")() !== 2) return 2;
  if (loop() !== 1 + 2 + 11 + 21) return 3;
  if (cond(true) !== 11 || cond(false) !== 2) return 4;
  let n: number | string = 1;
  const get = (): number | string => n;
  n = "s";
  if (get() !== "s") return 5;
  const u: unknown = (a: number): number => a;
  if (typeof u !== "function") return 6;
  return 0;
}
