import { Item } from "./item";
export class M<T> {
  value: T;
  next: Item<M<T>> | null = null;
  constructor(v: T) {
    this.value = v;
  }
}
