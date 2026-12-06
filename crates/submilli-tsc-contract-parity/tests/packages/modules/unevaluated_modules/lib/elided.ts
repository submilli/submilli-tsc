import { box } from "./state";

box.n = box.n + 300;
console.log("elided ran");

export const unused: number = 1;

export interface Shape {
  w: number;
}
