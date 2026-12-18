import assert from "node:assert/strict";
import test from "node:test";
import {
  RoomRequestGuard,
  applySubagentResumePrefix,
  parseDetectedSubagents,
  prependEarlierMessages,
  reconcileRoomMessages,
} from "../src/lib/dot/room-state.ts";

const mkMsg = (id, createdAt, sender = "assistant", text = "") => ({
  id,
  sender,
  text,
  createdAt,
  updatedAt: createdAt,
  replyToId: null,
  reactions: [],
  attachments: [],
  optionPicker: null,
});

test("reconcileRoomMessages clears stale room history on replace when switching to an empty room", () => {
  const roomAMsgs = [mkMsg("a1", "2026-12-17T01:00:00Z", "user", "hello A")];
  const switchedToEmpty = reconcileRoomMessages(roomAMsgs, [], "replace");
  assert.deepEqual(switchedToEmpty, []);

  const roomBMsgs = [mkMsg("b1", "2026-12-17T02:00:00Z", "assistant", "hello B")];
  const switchedToB = reconcileRoomMessages(roomAMsgs, roomBMsgs, "replace");
  assert.deepEqual(
    switchedToB.map((m) => m.id),
    ["b1"],
  );
});

test("reconcileRoomMessages preserves paginated older history during same-room incremental merge", () => {
  const existing = [
    mkMsg("m1", "2026-12-17T01:00:00Z", "user", "old 1"),
    mkMsg("m2", "2026-12-17T01:05:00Z", "assistant", "old 2"),
    mkMsg("m3", "2026-12-17T01:10:00Z", "user", "recent"),
  ];
  const incoming = [
    mkMsg("m2", "2026-12-17T01:05:00Z", "assistant", "old 2 updated"),
    mkMsg("m3", "2026-12-17T01:10:00Z", "user", "recent"),
    mkMsg("m4", "2026-12-17T01:12:00Z", "assistant", "new reply"),
  ];
  const merged = reconcileRoomMessages(existing, incoming, "merge");
  assert.deepEqual(
    merged.map((m) => m.id),
    ["m1", "m2", "m3", "m4"],
  );
  assert.equal(merged[1].text, "old 2 updated");
});

test("RoomRequestGuard rejects out-of-order async responses after rapid room or account switch", () => {
  const guard = new RoomRequestGuard();
  const reqA = guard.begin("acc1", "roomA");
  const reqB = guard.begin("acc1", "roomB");
  assert.equal(guard.isCurrent(reqA), false);
  assert.equal(guard.isCurrent(reqB), true);

  guard.invalidate();
  assert.equal(guard.isCurrent(reqB), false);

  const reqAcc2 = guard.begin("acc2", "roomB");
  assert.equal(guard.isCurrent(reqAcc2), true);
  assert.equal(guard.isCurrent(reqB), false);
});

test("prependEarlierMessages deduplicates overlapping pagination windows", () => {
  const current = [
    mkMsg("m3", "2026-12-17T01:03:00Z"),
    mkMsg("m4", "2026-12-17T01:04:00Z"),
  ];
  const page = [
    mkMsg("m1", "2026-12-17T01:01:00Z"),
    mkMsg("m2", "2026-12-17T01:02:00Z"),
    mkMsg("m3", "2026-12-17T01:03:00Z"),
  ];
  const res = prependEarlierMessages(current, page);
  assert.equal(res.addedCount, 2);
  assert.deepEqual(
    res.next.map((m) => m.id),
    ["m1", "m2", "m3", "m4"],
  );
});

test("parseDetectedSubagents extracts !ls and receipt IDs, skips GPT-6 Luna companion, and tracks default switch", () => {
  const msgs = [
    mkMsg(
      "r1",
      "2026-12-17T02:00:00Z",
      "assistant",
      [
        "会话模式：新会话",
        "- 子代理 1（主任务）：标识 = rainy_corner｜模型 = GPT-6.3 Astra｜推理程度 = Persistent",
        "- 子代理 2（陪跑任务）：标识 = luna_helper｜模型 = GPT-6 Luna｜推理程度 = Low",
      ].join("\n"),
    ),
    mkMsg(
      "r2",
      "2026-12-17T02:05:00Z",
      "assistant",
      [
        "历史主力子代理列表：",
        "- `rainy_corner`｜考研英语词汇｜GPT-6.3 Astra / Persistent",
        "- `sunny_arch`｜三套架构对比｜GPT-6.3 Astra / Max（当前默认主代理）",
      ].join("\n"),
    ),
  ];
  const parsed = parseDetectedSubagents(msgs);
  assert.equal(parsed.length, 2);
  assert.equal(parsed.some((s) => s.id === "luna_helper"), false);
  const sunny = parsed.find((s) => s.id === "sunny_arch");
  assert.equal(sunny?.isDefault, true);
  assert.equal(sunny?.effort, "Max");

  assert.equal(applySubagentResumePrefix("写一下第3页", "rainy_corner"), "!@rainy_corner 写一下第3页");
  assert.equal(applySubagentResumePrefix("!nu 换个思路", "rainy_corner"), "!@rainy_corner 换个思路");
  assert.equal(applySubagentResumePrefix("!@rainy_corner 写一下第3页", "rainy_corner"), "写一下第3页");
});
