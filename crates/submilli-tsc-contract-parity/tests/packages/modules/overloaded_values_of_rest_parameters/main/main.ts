// result: 0
import { count, join, label, pair, passed, tail } from "@t/ov";

let failed = 0;

function check(id: number, holds: boolean): void {
  if (!holds) {
    failed += 1;
    console.log(id);
  }
}

type Tagged =
  | { kind: "a"; run: typeof label }
  | { kind: "b"; run: typeof label; more: number };

type Mixed = { run: typeof label } | { run: (name: string, ...levels: number[]) => string; more: number };

function tagged(flag: boolean): Tagged {
  return flag ? { kind: "a", run: label } : { kind: "b", run: label, more: 1 };
}

function mixed(flag: boolean): Mixed {
  return flag ? { run: label } : { run: (name: string, ...levels: number[]) => name + levels.length, more: 1 };
}

function main(): string {
  const c = count;
  check(1, c() === "0:" && c("a") === "1:a" && c("a", "b") === "2:ab" && c(1, 2, 3) === "3:123");
  const l = label;
  check(2, l("a") === "a/undefined" && l("a", 1) === "a/1" && l("a", 1, 2) === "a/1" && l(5) === "5/undefined");
  const j = join;
  check(3, j("a") === "a,undefined,0" && j("a", "b", "c") === "a,b,1" && j(1, 2, 3) === "1,2,1");
  const p = passed;
  check(4, p("a") === 1 && p("a", 2) === 2 && p("a", undefined) === 2);
  check(5, p(1) === 1 && p(1, 2) === 2 && p(1, 2, 3) === 3);
  // Spreads.
  const numbers = [1, 2];
  const texts = ["x", "y"];
  check(6, c(...numbers) === "2:12" && c(0, ...numbers, 5, ...numbers) === "6:012512");
  check(7, c(...new Set(texts)) === "2:xy");
  check(8, l("a", ...numbers) === "a/1" && j("a", ...texts) === "a,x,1");
  const optional: [string, number?] = ["a"];
  check(9, p(...optional) === 1);
  // Generic.
  const t = tail;
  check(10, t(1, 2, 3).join() === "2,3" && t(0, ...numbers).join() === "1,2" && t(true).length === 0);
  check(11, t<string>("a", ...texts).join() === "x,y");
  // Rest parameters of tuples.
  const q = pair;
  check(12, q("a") === "a" && q(1) === "1" && q(1, "b") === "1+b");
  const two: [number, string] = [2, "c"];
  check(13, q(...two) === "2+c");
  // Off a field, a chain and a union's values.
  const holder: { run?: typeof label } = { run: label };
  check(14, holder.run?.("a", ...numbers) === "a/1" && holder.run?.("a") === "a/undefined");
  for (const flag of [true, false]) {
    check(15, tagged(flag).run("a", ...numbers) === "a/1");
    check(16, tagged(flag).run("a") === "a/undefined" && tagged(flag).run(3) === "3/undefined");
  }
  check(17, mixed(true).run("a", ...numbers) === "a/1" && mixed(false).run("a", ...numbers) === "a2");
  // At a function type of a rest parameter, and of none.
  const rest: (...items: number[]) => string = count;
  check(18, rest(1, 2) === "2:12" && rest(...numbers, 3) === "3:123");
  const none: () => string = count;
  check(19, none() === "0:");
  // The arguments run in order, after the callee.
  let order = "";
  const effect = (n: number): number => {
    order += n;
    return n;
  };
  const callee = (): typeof count => {
    order += "f";
    return count;
  };
  callee()(effect(1), ...[effect(2)], effect(3));
  callee()(effect(4));
  check(20, order === "f123f4");
  // More arguments than a function value takes.
  check(21, c(1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1).startsWith("300:"));
  return String(failed);
}
