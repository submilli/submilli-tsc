import { box } from "./state";

box.n = 5;
console.log("extra ran");

export class Extra {
  static made: number = box.n;
}
