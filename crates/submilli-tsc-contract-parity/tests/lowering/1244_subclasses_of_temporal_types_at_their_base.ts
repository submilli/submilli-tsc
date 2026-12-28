// result: 0
// A subclass of each `Temporal` type at its base (INT-132 (a), I-633): as an
// argument, a result, an element, a field and a variable. The types' methods
// take and return each other, one dense cycle of types, which the walk of
// row `generic-value-conversions`' rule explores once a type.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class MyDuration extends Temporal.Duration {
  own(): number {
    return this.days + 100;
  }
}
function readDuration(value: Temporal.Duration): number {
  return value.days;
}
function makeDuration(): Temporal.Duration {
  return new MyDuration(0, 0, 0, 1, 2);
}
class BoxDuration {
  held: Temporal.Duration = new MyDuration(0, 0, 0, 1, 2);
}
class MyInstant extends Temporal.Instant {
  own(): number {
    return this.epochMilliseconds + 100;
  }
}
function readInstant(value: Temporal.Instant): number {
  return value.epochMilliseconds;
}
function makeInstant(): Temporal.Instant {
  return new MyInstant(1000000n);
}
class BoxInstant {
  held: Temporal.Instant = new MyInstant(1000000n);
}
class MyPlainDate extends Temporal.PlainDate {
  own(): number {
    return this.day + 100;
  }
}
function readPlainDate(value: Temporal.PlainDate): number {
  return value.day;
}
function makePlainDate(): Temporal.PlainDate {
  return new MyPlainDate(2020, 1, 2);
}
class BoxPlainDate {
  held: Temporal.PlainDate = new MyPlainDate(2020, 1, 2);
}
class MyPlainDateTime extends Temporal.PlainDateTime {
  own(): number {
    return this.hour + 100;
  }
}
function readPlainDateTime(value: Temporal.PlainDateTime): number {
  return value.hour;
}
function makePlainDateTime(): Temporal.PlainDateTime {
  return new MyPlainDateTime(2020, 1, 2, 3);
}
class BoxPlainDateTime {
  held: Temporal.PlainDateTime = new MyPlainDateTime(2020, 1, 2, 3);
}
class MyPlainMonthDay extends Temporal.PlainMonthDay {
  own(): number {
    return this.day + 100;
  }
}
function readPlainMonthDay(value: Temporal.PlainMonthDay): number {
  return value.day;
}
function makePlainMonthDay(): Temporal.PlainMonthDay {
  return new MyPlainMonthDay(1, 2);
}
class BoxPlainMonthDay {
  held: Temporal.PlainMonthDay = new MyPlainMonthDay(1, 2);
}
class MyPlainTime extends Temporal.PlainTime {
  own(): number {
    return this.minute + 100;
  }
}
function readPlainTime(value: Temporal.PlainTime): number {
  return value.minute;
}
function makePlainTime(): Temporal.PlainTime {
  return new MyPlainTime(3, 4);
}
class BoxPlainTime {
  held: Temporal.PlainTime = new MyPlainTime(3, 4);
}
class MyPlainYearMonth extends Temporal.PlainYearMonth {
  own(): number {
    return this.month + 100;
  }
}
function readPlainYearMonth(value: Temporal.PlainYearMonth): number {
  return value.month;
}
function makePlainYearMonth(): Temporal.PlainYearMonth {
  return new MyPlainYearMonth(2020, 1);
}
class BoxPlainYearMonth {
  held: Temporal.PlainYearMonth = new MyPlainYearMonth(2020, 1);
}
class MyZonedDateTime extends Temporal.ZonedDateTime {
  own(): number {
    return this.epochMilliseconds + 100;
  }
}
function readZonedDateTime(value: Temporal.ZonedDateTime): number {
  return value.epochMilliseconds;
}
function makeZonedDateTime(): Temporal.ZonedDateTime {
  return new MyZonedDateTime(1000000n, "UTC");
}
class BoxZonedDateTime {
  held: Temporal.ZonedDateTime = new MyZonedDateTime(1000000n, "UTC");
}
function main(): number {
  const ownDuration = new MyDuration(0, 0, 0, 1, 2);
  check(readDuration(ownDuration) === 1, 1);
  check(makeDuration().days === 1, 2);
  const listDuration: Temporal.Duration[] = [ownDuration];
  listDuration.push(new MyDuration(0, 0, 0, 1, 2));
  check(listDuration.length === 2 && listDuration[1].days === 1, 3);
  const boxDuration: { value: Temporal.Duration } = { value: ownDuration };
  boxDuration.value = ownDuration;
  check(boxDuration.value.days === 1 && new BoxDuration().held.days === 1, 4);
  const atDuration: Temporal.Duration = ownDuration;
  check(atDuration instanceof MyDuration && atDuration.own() === 1 + 100, 5);
  check(atDuration.toString() === "P1DT2H", 6);
  const ownInstant = new MyInstant(1000000n);
  check(readInstant(ownInstant) === 1, 7);
  check(makeInstant().epochMilliseconds === 1, 8);
  const listInstant: Temporal.Instant[] = [ownInstant];
  listInstant.push(new MyInstant(1000000n));
  check(listInstant.length === 2 && listInstant[1].epochMilliseconds === 1, 9);
  const boxInstant: { value: Temporal.Instant } = { value: ownInstant };
  boxInstant.value = ownInstant;
  check(boxInstant.value.epochMilliseconds === 1 && new BoxInstant().held.epochMilliseconds === 1, 10);
  const atInstant: Temporal.Instant = ownInstant;
  check(atInstant instanceof MyInstant && atInstant.own() === 1 + 100, 11);
  check(atInstant.toString() === "1970-01-01T00:00:00.001Z", 12);
  const ownPlainDate = new MyPlainDate(2020, 1, 2);
  check(readPlainDate(ownPlainDate) === 2, 13);
  check(makePlainDate().day === 2, 14);
  const listPlainDate: Temporal.PlainDate[] = [ownPlainDate];
  listPlainDate.push(new MyPlainDate(2020, 1, 2));
  check(listPlainDate.length === 2 && listPlainDate[1].day === 2, 15);
  const boxPlainDate: { value: Temporal.PlainDate } = { value: ownPlainDate };
  boxPlainDate.value = ownPlainDate;
  check(boxPlainDate.value.day === 2 && new BoxPlainDate().held.day === 2, 16);
  const atPlainDate: Temporal.PlainDate = ownPlainDate;
  check(atPlainDate instanceof MyPlainDate && atPlainDate.own() === 2 + 100, 17);
  check(atPlainDate.toString() === "2020-01-02", 18);
  const ownPlainDateTime = new MyPlainDateTime(2020, 1, 2, 3);
  check(readPlainDateTime(ownPlainDateTime) === 3, 19);
  check(makePlainDateTime().hour === 3, 20);
  const listPlainDateTime: Temporal.PlainDateTime[] = [ownPlainDateTime];
  listPlainDateTime.push(new MyPlainDateTime(2020, 1, 2, 3));
  check(listPlainDateTime.length === 2 && listPlainDateTime[1].hour === 3, 21);
  const boxPlainDateTime: { value: Temporal.PlainDateTime } = { value: ownPlainDateTime };
  boxPlainDateTime.value = ownPlainDateTime;
  check(boxPlainDateTime.value.hour === 3 && new BoxPlainDateTime().held.hour === 3, 22);
  const atPlainDateTime: Temporal.PlainDateTime = ownPlainDateTime;
  check(atPlainDateTime instanceof MyPlainDateTime && atPlainDateTime.own() === 3 + 100, 23);
  check(atPlainDateTime.toString() === "2020-01-02T03:00:00", 24);
  const ownPlainMonthDay = new MyPlainMonthDay(1, 2);
  check(readPlainMonthDay(ownPlainMonthDay) === 2, 25);
  check(makePlainMonthDay().day === 2, 26);
  const listPlainMonthDay: Temporal.PlainMonthDay[] = [ownPlainMonthDay];
  listPlainMonthDay.push(new MyPlainMonthDay(1, 2));
  check(listPlainMonthDay.length === 2 && listPlainMonthDay[1].day === 2, 27);
  const boxPlainMonthDay: { value: Temporal.PlainMonthDay } = { value: ownPlainMonthDay };
  boxPlainMonthDay.value = ownPlainMonthDay;
  check(boxPlainMonthDay.value.day === 2 && new BoxPlainMonthDay().held.day === 2, 28);
  const atPlainMonthDay: Temporal.PlainMonthDay = ownPlainMonthDay;
  check(atPlainMonthDay instanceof MyPlainMonthDay && atPlainMonthDay.own() === 2 + 100, 29);
  check(atPlainMonthDay.toString() === "01-02", 30);
  const ownPlainTime = new MyPlainTime(3, 4);
  check(readPlainTime(ownPlainTime) === 4, 31);
  check(makePlainTime().minute === 4, 32);
  const listPlainTime: Temporal.PlainTime[] = [ownPlainTime];
  listPlainTime.push(new MyPlainTime(3, 4));
  check(listPlainTime.length === 2 && listPlainTime[1].minute === 4, 33);
  const boxPlainTime: { value: Temporal.PlainTime } = { value: ownPlainTime };
  boxPlainTime.value = ownPlainTime;
  check(boxPlainTime.value.minute === 4 && new BoxPlainTime().held.minute === 4, 34);
  const atPlainTime: Temporal.PlainTime = ownPlainTime;
  check(atPlainTime instanceof MyPlainTime && atPlainTime.own() === 4 + 100, 35);
  check(atPlainTime.toString() === "03:04:00", 36);
  const ownPlainYearMonth = new MyPlainYearMonth(2020, 1);
  check(readPlainYearMonth(ownPlainYearMonth) === 1, 37);
  check(makePlainYearMonth().month === 1, 38);
  const listPlainYearMonth: Temporal.PlainYearMonth[] = [ownPlainYearMonth];
  listPlainYearMonth.push(new MyPlainYearMonth(2020, 1));
  check(listPlainYearMonth.length === 2 && listPlainYearMonth[1].month === 1, 39);
  const boxPlainYearMonth: { value: Temporal.PlainYearMonth } = { value: ownPlainYearMonth };
  boxPlainYearMonth.value = ownPlainYearMonth;
  check(boxPlainYearMonth.value.month === 1 && new BoxPlainYearMonth().held.month === 1, 40);
  const atPlainYearMonth: Temporal.PlainYearMonth = ownPlainYearMonth;
  check(atPlainYearMonth instanceof MyPlainYearMonth && atPlainYearMonth.own() === 1 + 100, 41);
  check(atPlainYearMonth.toString() === "2020-01", 42);
  const ownZonedDateTime = new MyZonedDateTime(1000000n, "UTC");
  check(readZonedDateTime(ownZonedDateTime) === 1, 43);
  check(makeZonedDateTime().epochMilliseconds === 1, 44);
  const listZonedDateTime: Temporal.ZonedDateTime[] = [ownZonedDateTime];
  listZonedDateTime.push(new MyZonedDateTime(1000000n, "UTC"));
  check(listZonedDateTime.length === 2 && listZonedDateTime[1].epochMilliseconds === 1, 45);
  const boxZonedDateTime: { value: Temporal.ZonedDateTime } = { value: ownZonedDateTime };
  boxZonedDateTime.value = ownZonedDateTime;
  check(boxZonedDateTime.value.epochMilliseconds === 1 && new BoxZonedDateTime().held.epochMilliseconds === 1, 46);
  const atZonedDateTime: Temporal.ZonedDateTime = ownZonedDateTime;
  check(atZonedDateTime instanceof MyZonedDateTime && atZonedDateTime.own() === 1 + 100, 47);
  check(atZonedDateTime.toString() === "1970-01-01T00:00:00.001+00:00[UTC]", 48);
  return failed;
}
