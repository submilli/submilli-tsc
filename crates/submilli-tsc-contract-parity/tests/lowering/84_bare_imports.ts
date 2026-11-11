// result: 3
// console: ran
// The two imports that bind nothing, `import "pkg"` and `import {} from
// "pkg"`, import their package as any other import does; a generic
// function called with a written type argument.
import "submilli:fs";
import {} from "submilli:uuid";
function other<T>(x: T): T {
  return x;
}
function main(): number {
  console.log("ran");
  return other<number>(3);
}
