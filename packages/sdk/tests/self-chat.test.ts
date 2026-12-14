import { test } from "node:test";
import { strict as assert } from "node:assert";
import { createMockTransport } from "../src/mock.ts";

test("personal notes reopen without adding peers or waiting for delivery", async () => {
  const mock = createMockTransport({ latency: [0, 0], ambient: false });
  try {
    const chat = await mock.invoke("self_chat", {});
    assert.equal(chat.selfChat, true);
    assert.equal(chat.members.length, 1);
    const note = await mock.invoke("send_message", { id: chat.id, body: "Weekend list" });
    assert.equal(note.delivery, "delivered");
    const again = await mock.invoke("self_chat", {});
    assert.equal(again.id, chat.id);
    assert.equal(again.lastMessage?.body, "Weekend list");
    await assert.rejects(mock.invoke("add_members", { id: chat.id, members: ["other"] }));
  } finally {
    mock.dispose();
  }
});
