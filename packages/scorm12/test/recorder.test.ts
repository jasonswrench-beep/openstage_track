import { expect, test } from "vitest";
import type { CallRecord } from "../src/calls.ts";
import { type Message, Recorder } from "../src/recorder.ts";

const call = { function: "LMSCommit" } as CallRecord;

function fakeServer() {
  const sent: { seqs: number[]; unloading: boolean }[] = [];
  const replies: { resolve: () => void; reject: (error: Error) => void }[] = [];
  const recorder = new Recorder((body, unloading) => {
    const messages = JSON.parse(body) as Message[];
    sent.push({ seqs: messages.map((message) => message.seq), unloading });
    return new Promise((resolve, reject) => replies.push({ resolve, reject }));
  }, 0);
  const settle = () => new Promise((resolve) => setTimeout(resolve, 10));
  return { sent, replies, recorder, settle };
}

test("sends one batch at a time and repeats what failed", async () => {
  const { sent, replies, recorder, settle } = fakeServer();
  recorder.call(call);
  recorder.call(call);
  recorder.call(call);
  expect(sent.map((batch) => batch.seqs)).toEqual([[1]]);
  replies[0]?.resolve();
  await settle();
  replies[1]?.reject(new Error("offline"));
  await settle();
  replies[2]?.resolve();
  await settle();
  expect(sent.map((batch) => batch.seqs)).toEqual([[1], [2, 3], [2, 3]]);
});

test("closing sends everything unconfirmed, then each later call at once", async () => {
  const { sent, replies, recorder, settle } = fakeServer();
  recorder.call(call);
  recorder.call(call);
  recorder.close();
  recorder.close();
  recorder.call(call);
  replies[0]?.resolve();
  await settle();
  expect(sent).toEqual([
    { seqs: [1], unloading: false },
    { seqs: [1, 2, 3], unloading: true },
    { seqs: [4], unloading: true },
  ]);
});
