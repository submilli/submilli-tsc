import { box } from "./state";

box.n = box.n + 2000;
console.log("points ran");

export interface Point {
  x: number;
}
