// result: 0
// `Array.from` read as a value: an overload set, each signature called, and
// converted to a function type of one signature (CD-035, I-909).

let failed = 0;

function check(id: number, holds: boolean): void {
  if (!holds) {
    failed += 1;
    console.log(id);
  }
}

interface Copier {
  copy: typeof Array.from;
}

function copied(run: (texts: Iterable<string>) => string[], text: string): string {
  return run(text).join();
}

function main(): string {
  const from = Array.from;
  check(1, from === Array.from && typeof from === "function");
  check(2, from([1, 2]).join() === "1,2" && from("ab").join() === "a,b");
  check(3, from([1, 2], (n) => n * 2).join() === "2,4");
  check(4, from({ length: 3 }, (_, i) => i).join() === "0,1,2");
  check(5, from(new Set(["x"])).join() === "x" && from(new Map([["a", 1]]))[0]![1] === 1);
  check(6, from<number>([3]).join() === "3");
  const copier: Copier = { copy: Array.from };
  check(7, copier.copy([1]).length === 1);
  const plain: (values: Iterable<number>) => number[] = Array.from;
  check(8, plain(new Set([1, 2])).join() === "1,2" && plain === plain);
  const mapped: (values: string[], by: (text: string, at: number) => number) => number[] = Array.from;
  check(9, mapped(["a", "bb"], (text, at) => text.length + at).join() === "1,3");
  check(10, copied(Array.from, "abc") === "a,b,c");
  const byIndex: (of: { readonly length: number }, by: (none: unknown, at: number) => number) => number[] = Array.from;
  check(11, from<number, string>([5], (n) => `${n}!`).join() === "5!" && byIndex({ length: 3 }, (_, i) => i).join() === "0,1,2");
  const { from: taken } = Array;
  check(12, taken([6]).join() === "6");
  let caught = "";
  try {
    from([1], (n) => {
      throw new Error(`at ${n}`);
    });
  } catch (error) {
    caught = error instanceof Error ? error.message : "";
  }
  check(13, caught === "at 1");
  const xs = [1];
  check(14, typeof xs.find === "function" && xs.filter !== undefined);
  return String(failed);
}
