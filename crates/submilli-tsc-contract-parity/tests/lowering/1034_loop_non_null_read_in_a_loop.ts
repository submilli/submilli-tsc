// result: sa,5,5,
// Way (b): the `x` of `x!` is read as a `string`, though the loop's second
// turn holds `5`.
// In `submilli` mode each read has the type of a finished analysis (row
// `loop-incomplete-narrowing`, O-130, PRF-026), so the script runs as
// JavaScript.
function f(c: boolean): string {
  let x: string | number | null = "a";
  let acc = "";
  let i = 0;
  while (i < 3) {
    i = i + 1;
    if (typeof x === "string") {
      acc = acc.concat("s");
    }
    acc = acc.concat(String(x!), ",");
    if (c) {
      x = 5;
    }
  }
  return acc;
}
function main(): string {
  return f(true);
}
