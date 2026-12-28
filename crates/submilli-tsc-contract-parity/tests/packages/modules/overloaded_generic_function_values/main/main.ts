// result: 0
import { box, either, key, last, load, type Box } from "@t/ov";

let failed = 0;

function check(id: number, holds: boolean): void {
  if (!holds) {
    failed += 1;
    console.log(id);
  }
}

interface Boxer {
  (value: number): { value: number };
}

type Of<T> = (value: T) => Box<T>;

function apply(run: (value: number) => { value: number }, value: number): number {
  return run(value).value;
}

function optional(run?: (value: number) => Box<number>): number | undefined {
  return run?.(4).value;
}

function fallback(run: (value: number) => Box<number> = box): number {
  return run(5).value;
}

function every(...runs: ((value: number) => Box<number>)[]): number {
  return runs.reduce((sum, run) => sum + run(1).value, 0);
}

function through<T>(value: unknown): T {
  const run: (value: unknown) => T = load;
  return run(value);
}

function boxer(): (value: string) => Box<string> {
  return box;
}

class Kept {
  static run: (value: number) => Box<number> = box;
}

function main(): string {
  const b = box;
  check(1, b("a").value === "a" && b(1, 2)[0]!.value === 1 && b<number>(3).value === 3);
  const k = key;
  check(2, k("a") === "a=undefined" && k("b", 3) === "b=3");
  const e = either;
  check(3, e("a") === "a!" && e([1, 2], 1) === 2);
  // At a plain function type.
  const first: (value: number) => { value: number } = box;
  const second: (value: number, times: number) => Box<number>[] = box;
  check(4, first(4).value === 4 && second(4, 1)[0]!.value === 4);
  const plain: (value: string) => string = either;
  const generic: (value: number[], at: number) => number | undefined = either;
  check(5, plain("x") === "x!" && generic([1, 2], 1) === 2);
  check(6, apply(box, 5) === 5 && optional(box) === 4 && optional() === undefined && fallback() === 5);
  check(7, every(box, box) === 2 && boxer()("z").value === "z" && Kept.run(6).value === 6);
  check(8, [1, 2].map((value) => first(value).value).join() === "1,2");
  const holder: { run: (value: string) => Box<string> } = { run: box };
  const list: ((value: string) => Box<string>)[] = [box];
  check(9, holder.run("h").value === "h" && list[0]!("l").value === "l");
  const called: Boxer = box;
  const alias: Of<number> = box;
  check(10, called(1).value === 1 && alias(2).value === 2);
  check(11, (box as (value: string) => Box<string>)("c").value === "c");
  // One of a union's members, a branch, a comma, an assignment's value.
  const maybe: ((value: string) => Box<string>) | undefined = box;
  check(12, maybe?.("m").value === "m");
  const branch: (value: number) => Box<number> = failed > 0 ? (value) => ({ value: 0 }) : box;
  check(13, branch(3).value === 3);
  let steps = 0;
  const comma: (value: number) => Box<number> = (steps++, box);
  let set: typeof box;
  const assigned: (value: number) => Box<number> = (set = box);
  check(14, comma(3).value === 3 && steps === 1 && assigned(4).value === 4 && set("s").value === "s");
  // At a generic function type of its own type parameters.
  const same: <T>(value: T) => Box<T> = box;
  check(15, same("g").value === "g" && same(1).value === 1);
  // Instantiated, at one signature and at several.
  const numbers = box<number>;
  check(16, numbers(4).value === 4 && numbers(4, 1)[0]!.value === 4);
  const one = key<"a">;
  const two = key<"a", number>;
  check(17, one("a") === "a=undefined" && two("a", 4) === "a=4");
  // The type arguments reach the implementation.
  const l = load;
  check(18, l<number>(3) + 1 === 4 && l<string[]>("a", true)[0] === "a");
  check(19, through<number>(5) === 5);
  const caught = (run: () => unknown): boolean => {
    try {
      run();
      return false;
    } catch (error) {
      return error instanceof TypeError;
    }
  };
  const typed: (value: unknown) => number = load;
  const bound = load<number>;
  check(20, caught(() => l<number>("a")) && caught(() => typed("a")) && caught(() => bound("a")));
  check(21, caught(() => through<number>("a")));
  // Received as the first signature, called with an argument more: the
  // implementation's second type parameter is given none.
  const taken: (first: unknown, second: unknown) => number = last;
  check(22, taken("a", 5) === 5 && last<string, number>("a", 6) === 6 && l === load);
  return String(failed);
}
