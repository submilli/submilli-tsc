import { box } from "./state";

box.n = box.n + 40;
console.log("tags ran");

export interface Tag {
  label: string;
}
