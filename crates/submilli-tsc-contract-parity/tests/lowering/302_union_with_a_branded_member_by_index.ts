// result: 0
// An element by an array index of a union with a branded primitive member
// (INT-033's review, round 3): the union's element route reads it by index
// in each `typeof` group, the string's character and the array's element,
// as before INT-033; a brand's member named by an array index is no
// brand's reading.
function a(x: (string & { 1?: string }) | string[]): string | undefined {
  return x[1];
}
function b(x: (string & { 0?: string }) | string[]): string | undefined {
  return x["0"];
}
function main(): number {
  if ([a("ab"), a(["p", "q"])].join(",") !== "b,q") return 1;
  if ([b("ab"), b(["p", "q"])].join(",") !== "a,p") return 2;
  return 0;
}
