const test = require("node:test");
const assert = require("node:assert/strict");
const state = require("./state.js");

test("parseHash supports all project routes", () => {
  assert.deepEqual(state.parseHash("#/projects").page, "projects");
  const files = state.parseHash("#/p/demo/files");
  assert.equal(files.page, "files");
  assert.equal(files.project, "demo");
  const run = state.parseHash("#/p/demo/recon/run-123");
  assert.equal(run.page, "recon-run");
  assert.equal(run.runId, "run-123");
  const review = state.parseHash("#/p/demo/review?run=r1");
  assert.equal(review.page, "review");
  assert.equal(review.runId, "r1");
});

test("projectHash encodes project and query", () => {
  assert.equal(state.projectHash("demo", "files"), "#/p/demo/files");
  assert.equal(
    state.projectHash("demo", "review", { run: "r1" }),
    "#/p/demo/review?run=r1",
  );
});

test("review safety rules keep risky outcomes unbulkable", () => {
  for (const outcome of ["ambiguous", "potential", "pending_review", "conflict"]) {
    assert.equal(state.shouldAvoidDefaultConfirm(outcome), true);
  }
  assert.equal(state.canBulkConfirm("ambiguous"), false);
  assert.equal(state.canBulkConfirm("potential"), false);
  assert.equal(state.canBulkConfirm("matched"), true);
});

test("summary counts merge both sides with labels", () => {
  const rows = state.mergeOutcomeCounts({
    outcomesA: { matched: "2", ambiguous: "1" },
    outcomesB: { matched: "1", unmatched: "3" },
  });
  assert.deepEqual(rows.map((r) => r.outcome), ["ambiguous", "matched", "unmatched"]);
  assert.equal(rows.find((r) => r.outcome === "matched").label, "Đã khớp");
});
