import { test } from "node:test";
import { strict as assert } from "node:assert";
import { createMycel } from "../src/client.ts";
import { createMockTransport } from "../src/mock.ts";
import type { Transport } from "../src/transport.ts";

test("signed code review, response and admin approval are separate commands", async () => {
  const calls: unknown[] = [];
  const transport = {
    async invoke(name: string, args: unknown) {
      calls.push([name, args]);
      return null;
    },
  } as Transport;
  const { chat } = createMycel(transport);
  await chat.createGroupInvite("room");
  await chat.previewGroupInvite("MG1-caseSensitive");
  await chat.respondGroupInvite("MG1-caseSensitive");
  await chat.previewGroupInvite("MR1-Response");
  await chat.approveGroupInvite("MR1-Response");
  await chat.revokeGroupInvite("room");
  assert.deepEqual(calls, [
    ["group_invite_create", { id: "room" }],
    ["group_invite_preview", { code: "MG1-caseSensitive" }],
    ["group_invite_respond", { code: "MG1-caseSensitive" }],
    ["group_invite_preview", { code: "MR1-Response" }],
    ["group_invite_approve", { code: "MR1-Response" }],
    ["group_invite_revoke", { id: "room" }],
  ]);
});

test("the preview never claims to verify signatures and applies resource choices independently", async () => {
  const mock = createMockTransport({ latency: [0, 0], ambient: false });
  const { network, chat } = createMycel(mock);
  try {
    await assert.rejects(chat.previewGroupInvite("MG1-demo"), /connected Mycel runtime/);
    const settings = await network.setResources({ relay: false });
    assert.equal(settings.cacheMiB, 1024);
    assert.equal(settings.relay, false);
    const off = await network.setResources({ cacheMiB: 0 });
    assert.equal(off.cacheMiB, 0);
    assert.equal(off.relay, false);
    await assert.rejects(network.setResources({ cacheMiB: 1025, relay: true }));
    await assert.rejects(network.setResources({}));
    assert.deepEqual(await network.resources(), off);
  } finally {
    mock.dispose();
  }
});
