// result: ab
// Way (a) in one loop: the walk's question about `x`, asked inside `w`'s
// unfinished analysis, loses its mark, and `w` after the loop is a `number`.
// In `submilli` mode each read has the type of a finished analysis (row
// `loop-incomplete-narrowing`, O-130, PRF-026), so the script runs as
// JavaScript.
function h(c: boolean): string {
  let x: string | number | null = null;
  let w: string | number = 1;
  let acc = "";
  let i = 0;
  while (i < 3) {
    i = i + 1;
    if (typeof w === "number") {
    }
    if (typeof x === "number") {
    }
    const v1: string | number = (x || 7);
    w = v1;
    if (c) {
      x = "ab";
    }
  }
  return acc.concat(String(w));
}
function main(): string {
  return h(true);
}
