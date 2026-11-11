// result: 0
// console: hello world!
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function tidy(text: string): string {
  return text.trim().toLowerCase().replaceAll("  ", " ").concat("!");
}
function main(): number {
  check(tidy("  Hello  World ") === "hello world!", 1);
  check("a-b-c".replace("-", "+") === "a+b-c", 2);
  check("a-b-c".replaceAll("-", "+") === "a+b+c", 3);
  check("abc".toUpperCase().toLowerCase().length === 3, 4);
  check(Math.floor(Math.sqrt(Math.abs(-17))) === 4, 5);
  check(String(Math.round(2.4)).padStart(3, "0") === "002", 6);
  check(Number(String(12).concat("3")) === 123, 7);
  console.log(tidy("  Hello  World "));
  return failed;
}
