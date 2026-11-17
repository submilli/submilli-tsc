// result: number,string,boolean,undefined,object,object,bigint,function,object
// `typeof x` as a value (INT-020): the operand held, then its tag.
function f(): number { return 1; }
function t(x: unknown): string { return typeof x; }
function main(): string {
  const g: () => number = f;
  return [t(1), t("a"), t(true), t(undefined), t(null), t({}), t(1n), t(g), t([1])].join(",");
}
