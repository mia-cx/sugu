import { active, type Label } from "./ranking.ts";

function show(labels: Label[]) {
  const rows = active(Object.freeze(labels));
  console.log(rows.length);
  for (const row of rows) console.log(row.name, row.count);
}

show([
  { name: "web", count: 3 },
  { name: "docs", count: 12 },
  { name: "old", count: 0 },
  { name: "build", count: 1 },
  { name: "api", count: 12 },
  { name: "worker", count: 3 },
]);
show([]);
show([{ name: "tests", count: 2 }]);
