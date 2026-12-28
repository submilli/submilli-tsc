// result: 0
import * as ov from "@t/ov";
import { format, isText, log, parse } from "@t/ov";

let failed = 0;

function check(id: number, holds: boolean): void {
  if (!holds) {
    failed += 1;
    console.log(id);
  }
}

interface Holder {
  run: typeof format;
  spare?: typeof parse;
}

class Kept {
  static shared = format;
  own = format;
  read(): typeof format {
    return this.own;
  }
}

function pass<F>(value: F): F {
  return value;
}

function bounded<F extends typeof format>(value: F): string {
  return `${value("abc")}${value(1)}`;
}

function received(value: typeof format, fallback = format): string {
  return `${value("ab")}${fallback(2)}`;
}

function apply<R>(value: (n: number) => R): R {
  return value(7);
}

let held: typeof format | null = null;

function main(): string {
  // Each signature.
  const f = parse;
  check(1, f("12") === 12);
  check(2, f("ff", 16) === 255);
  const g = format;
  const length: number = g("abc");
  const text: string = g(5);
  check(3, length === 3 && text === "#5");
  const l = log;
  l("a");
  check(4, l("b", true) === "echo:b");
  // A guard's signature narrows.
  const t = isText;
  const value: unknown = pass<unknown>("abc");
  check(5, t(value) && value.length === 3);
  check(6, t("", true) === false);
  // One value.
  check(7, f === parse && g === ov.format && pass<unknown>(f) !== pass<unknown>(g));
  check(8, typeof f === "function");
  // A callback, at the signature it is taken as.
  check(9, [1, 2].map(format).join() === "#1,#2");
  check(10, apply(format) === "#7");
  const one: (v: string) => number = format;
  check(11, one("four") === 4 && one === format);
  check(12, ["a", "", "b"].map(isText).join() === "true,true,true");
  // A field, an element, a parameter, a return, a bound.
  const holder: Holder = { run: format };
  check(13, holder.run("ab") === 2 && holder.run(3) === "#3");
  check(14, holder.spare?.("1") === undefined);
  holder.spare = parse;
  check(15, holder.spare("z", 36) === 35 && holder.spare?.("7") === 7);
  const list = [format, format];
  check(16, list.map((each) => each("xy")).join() === "2,2");
  const kept = new Kept();
  check(17, kept.own(1) === "#1" && kept.read()("abc") === 3 && Kept.shared(4) === "#4");
  check(18, received(format) === "2#2");
  check(19, pass(format)("abc") === 3 && bounded(format) === "3#1");
  const table = new Map<string, typeof format>([["f", format]]);
  check(20, table.get("f")?.(9) === "#9");
  // A closure's capture, a module's variable, a conditional.
  check(21, (() => g("abcd"))() === 4);
  held = format;
  check(22, held(6) === "#6");
  const chosen: typeof format = list.length > 1 ? format : list[0]!;
  check(23, chosen("42") === 2);
  const maybe: typeof format | undefined = list.length > 5 ? undefined : format;
  check(24, maybe?.("ab") === 2 && (maybe ?? format)(8) === "#8");
  check(25, (format as (v: number) => string)(3) === "#3");
  return String(failed);
}
