// result: 0,1,0,1,1|0,1,0,1,1
// Way (a), with an assignment between the read and the loop: the `w` of
// `const v1 = w` is read as a `string`, as `w = (x! || id("b"))` took its
// type from the `x!` of an unfinished analysis; the loop's second turn
// holds `1` (found by INT-027's fuzz, profile `recipe`).
// In `submilli` mode each read has the type of a finished analysis (row
// `loop-incomplete-narrowing`, O-130, PRF-026), so the script runs as
// JavaScript.
function id<T>(v: T): T {
  return v;
}
function h(c: boolean): string {
  let x: string | number | null = "a";
  let y: string | number | null = 5;
  let b: boolean | string = true;
  let w: string | number = "s";
  let acc = "";
  let i = 0;
  while (i < 2) {
    i = i + 1;
    if (x === null) {
      acc = acc.concat("s");
    }
    if (x) {
      acc = acc.concat(String((!y ? 1 : 0)), ",");
    }
    acc = acc.concat(String((b && x! ? 1 : "s")), ",");
    w = (x! || id("b"));
    const v1 = w;
    w = v1;
    if (b) {
      x = i;
    }
  }
  return acc.concat(String(w));
}
function main(): string {
  return h(true).concat("|", h(false));
}
