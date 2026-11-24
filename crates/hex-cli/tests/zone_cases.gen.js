// T165: what Node's `Intl` gives for named time zones, for
// `zone_cases.hex`.
//
// `node zone_cases.gen.js` rewrites `zone_cases.node`: one line per case,
// tab-separated: the zone as written, the milliseconds since 1970, what
// `toLocaleString(undefined, {timeZone})` gives in `en-US`, and the
// getters as `zone_cases.hex` prints them (year, month from 0, day,
// hours, minutes, seconds, milliseconds, day of the week, and
// `getTimezoneOffset`).
//
// The moments are around each change of offset in 2024 in each zone,
// found by stepping through the year (a minute before, the last
// millisecond before, the change, and half an hour and an hour after), so
// the hour the clocks skip and the one they repeat are both there; and a
// few moments elsewhere: noon in January and July, the Samoa day that
// never happened, and dates in the 1970s and 1990s. Older dates are left
// out: databases built with and without `backzone` differ there.
const fs = require("fs");
const path = require("path");

const zones = [
  "America/New_York",
  "America/Los_Angeles",
  "America/St_Johns",
  "America/Sao_Paulo",
  "America/Santiago",
  "Europe/London",
  "Europe/Berlin",
  "Europe/Dublin",
  "Africa/Cairo",
  "Asia/Jakarta",
  "Asia/Kolkata",
  "Asia/Kathmandu",
  "Asia/Tokyo",
  "Australia/Sydney",
  "Australia/Lord_Howe",
  "Pacific/Chatham",
  "Pacific/Apia",
  "Etc/GMT+5",
  "UTC",
  "+05:30",
  "-0300",
  "asia/jakarta",
];

const parts = (ms, timeZone) => {
  const format = new Intl.DateTimeFormat("en-US", {
    timeZone,
    year: "numeric",
    month: "numeric",
    day: "numeric",
    hour: "numeric",
    minute: "numeric",
    second: "numeric",
    weekday: "short",
    hourCycle: "h23",
    era: "short",
  });
  const p = {};
  for (const { type, value } of format.formatToParts(new Date(ms))) {
    p[type] = value;
  }
  const year = p.era === "BC" ? 1 - Number(p.year) : Number(p.year);
  const day = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"].indexOf(p.weekday);
  const local = Date.UTC(year, p.month - 1, p.day, p.hour, p.minute, p.second);
  const offset = (local - (ms - (((ms % 1000) + 1000) % 1000))) / 60000;
  const millis = ((ms % 1000) + 1000) % 1000;
  return `${year}-${p.month - 1}-${Number(p.day)} ${Number(p.hour)}:${Number(p.minute)}:${Number(p.second)}.${millis} day=${day} off=${Math.trunc(-offset) + 0}`;
};

const offset = (ms, timeZone) => {
  const format = new Intl.DateTimeFormat("en-US", {
    timeZone,
    timeZoneName: "longOffset",
  });
  return format.formatToParts(new Date(ms)).find((p) => p.type === "timeZoneName").value;
};

const moments = (timeZone) => {
  const out = new Set();
  const start = Date.UTC(2024, 0, 1);
  const end = Date.UTC(2025, 0, 1);
  const hour = 3600000;
  out.add(Date.UTC(2024, 0, 15, 12));
  out.add(Date.UTC(2024, 6, 15, 12));
  out.add(Date.UTC(1975, 5, 1, 3, 4, 5, 678));
  out.add(Date.UTC(1999, 11, 31, 23, 59, 59, 999));
  out.add(Date.UTC(2011, 11, 30, 10));
  let before = offset(start, timeZone);
  for (let t = start + hour / 4; t <= end; t += hour / 4) {
    const now = offset(t, timeZone);
    if (now === before) continue;
    // The change is in the last quarter hour: find its minute.
    let change = t - hour / 4;
    while (offset(change, timeZone) === before) change += 60000;
    for (const d of [-60000, -1, 0, hour / 2, hour]) out.add(change + d);
    before = now;
  }
  return [...out].sort((a, b) => a - b);
};

const lines = [];
for (const timeZone of zones) {
  for (const ms of moments(timeZone)) {
    const shown = new Date(ms).toLocaleString("en-US", { timeZone });
    lines.push([timeZone, ms, shown, parts(ms, timeZone)].join("\t"));
  }
}
fs.writeFileSync(
  path.join(__dirname, "zone_cases.node"),
  `# node ${process.version}, tz ${process.versions.tz}\n${lines.join("\n")}\n`,
);
