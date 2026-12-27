import { n } from "./n";

export const a: number = n;

if (a > 0) {
  throw new Error(`evaluation ${a}`);
}

console.log("not reached");
