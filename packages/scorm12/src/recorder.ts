import type { CallRecord } from "./calls.ts";

type Body = ({ kind: "call" } & CallRecord) | { kind: "closing" } | ({ kind: "opened" | "navigate" } & Record<string, unknown>);

export type Message = { seq: number } & Body;

/** Posts a JSON body. `unloading` asks for delivery that outlives the page. */
export type Send = (body: string, unloading: boolean) => Promise<void>;

/**
 * Delivers records to the server in order. Everything the server has not
 * confirmed is sent again when the page closes; the server drops repeats by
 * sequence number.
 */
export class Recorder {
  readonly #send: Send;
  readonly #retryDelay: number;
  #unconfirmed: Message[] = [];
  #nextSeq = 1;
  #sending = false;
  #closing = false;

  constructor(send: Send, retryDelay = 250) {
    this.#send = send;
    this.#retryDelay = retryDelay;
  }

  call(record: CallRecord): void {
    this.add({ kind: "call", ...record });
  }

  add(body: Body): void {
    const message = { seq: this.#nextSeq++, ...body };
    if (this.#closing) {
      this.#sendLast([message]);
      return;
    }
    this.#unconfirmed.push(message);
    void this.#pump();
  }

  /** Waits until the server has everything, but no longer than `patience` milliseconds. */
  async delivered(patience: number): Promise<void> {
    const deadline = Date.now() + patience;
    while (this.#unconfirmed.length > 0 && Date.now() < deadline) await new Promise((resolve) => setTimeout(resolve, 10));
  }

  /** The page is going away. Calls the course makes from now on are sent at once. */
  close(): void {
    if (this.#closing) return;
    this.#closing = true;
    this.#unconfirmed.push({ seq: this.#nextSeq++, kind: "closing" });
    this.#sendLast(this.#unconfirmed);
  }

  async #pump(): Promise<void> {
    if (this.#sending) return;
    this.#sending = true;
    while (this.#unconfirmed.length > 0 && !this.#closing) {
      const batch = [...this.#unconfirmed];
      try {
        await this.#send(JSON.stringify(batch), false);
        this.#unconfirmed.splice(0, batch.length);
      } catch {
        await new Promise((resolve) => setTimeout(resolve, this.#retryDelay));
      }
    }
    this.#sending = false;
  }

  #sendLast(messages: Message[]): void {
    this.#send(JSON.stringify(messages), true).catch(() => {
      // The page is closing, so nothing can retry. The server reports the gap.
    });
  }
}
