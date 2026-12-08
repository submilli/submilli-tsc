// result: 0
// Row `missing-value` (INT-010), upstream's front-end test
// `undefined_places.ts` (SUB-2148) as a script: a read that may find no
// value and goes straight into a place whose declared type names
// `undefined` takes `undefined`: a `| undefined` return or variable, an
// optional parameter, an optional field. `unknown` does not count, nor
// (D-768, until INT-141) a field TypeScript narrows by the assignment.
let failures = 0;
function check(ok: boolean, what: string): void {
  if (!ok) {
    console.log(what);
    failures++;
  }
}
interface Item {
  name: string;
}
interface Box {
  value?: string;
}
const someArray: number[] = [1];
function priceOrNone(item: Item): number | undefined {
  return someArray[100];
}
function price(item: Item): number {
  return someArray[100];
}
function show(g?: string[]): string {
  return g === undefined ? "none" : g.join(",");
}
function optionalGeneric<T>(x?: T): string {
  return x === undefined ? "none" : "some";
}
class Holder {
  value?: string;
}
function pick(h: Holder): Holder {
  return h;
}
function takes(x: unknown): string {
  return String(x);
}
function main(): number {
  const item: Item = { name: "x" };
  const groups: Record<string, string[]> = {};
  const seen: Record<string, Item> = {};
  check(priceOrNone(item) === undefined, "a return typed `number | undefined`");
  check((priceOrNone(item) ?? 0) === 0, "price(item) ?? 0 with `number | undefined`");
  let threw = false;
  try {
    console.log(price(item) ?? 0);
  } catch (e) {
    threw = true;
  }
  check(threw, "price(item) ?? 0 with `number` throws inside price");
  const v: Item | undefined = seen["key"];
  check(v === undefined, "an annotated `| undefined` variable");
  check(show(groups["k"]) === "none", "an optional parameter");
  const box: Box = { value: ({} as Record<string, string>)["k"] };
  check(box.value === undefined, "an optional field");
  const arrow = (): number | undefined => someArray[100];
  check(arrow() === undefined, "an expression-bodied arrow with a declared return");
  check(optionalGeneric(seen["key"]) === "none", "a generic optional parameter");
  const holder = new Holder();
  pick(holder).value = ({} as Record<string, string>)["k"];
  check(holder.value === undefined, "an assignment to an optional field TypeScript does not narrow");
  // A field TypeScript narrows by the assignment takes no missing value
  // (D-768, until INT-141): the read throws.
  let narrowedThrew = false;
  try {
    holder.value = ({} as Record<string, string>)["k"];
  } catch (e) {
    narrowedThrew = e instanceof Error && e.name === "MissingValueError";
  }
  check(narrowedThrew, "an assignment to an optional field TypeScript narrows throws");
  const values: (string | undefined)[] = [];
  values.push(({} as Record<string, string>)["k"]);
  check(values.length === 1 && values[0] === undefined, "a built-in slot instantiated with `undefined`");
  let unknownThrew = false;
  try {
    console.log(takes(seen["key"]));
  } catch (e) {
    unknownThrew = true;
  }
  check(unknownThrew, "an `unknown` parameter does not take a missing value");
  return failures;
}
