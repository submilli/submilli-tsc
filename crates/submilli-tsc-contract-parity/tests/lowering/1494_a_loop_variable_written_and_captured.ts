// result: 5,5,x
// The variable of a `for…of` head whose type holds `undefined`, assigned in the
// body and then captured (I-1554, SUB-2908): the module loads since
// `submilli-engine` 0.6.9.
function run(ws: (number | undefined)[]): string {
  for (let r of ws) {
    r = 5;
    const g = () => r;
    return String(g() ?? 4);
  }
  return "";
}
function text(ws: (string | null)[]): string {
  for (let r of ws) {
    r = "x";
    const g = () => r;
    return g() ?? "none";
  }
  return "";
}
function main(): string {
  return [run([undefined]), run([1]), text([null])].join();
}
