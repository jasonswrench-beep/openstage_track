import { once } from "node:events";
import { createServer, type RequestListener } from "node:http";
import { createServer as createSecureServer } from "node:https";
import type { AddressInfo } from "node:net";
import { extname } from "node:path";

const TYPES: Record<string, string> = { ".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8" };

export interface Website {
  /** Such as `http://127.0.0.1:50123`. */
  origin: string;
  stop(): void;
}

/** Serves files as another website would. Its own port makes it one to a browser. A value that is an address sends the
    browser there. With a certificate for `localhost`, it uses https. */
export async function startWebsite(files: Record<string, string>, secure?: { cert: Buffer; key: Buffer }): Promise<Website> {
  const answer: RequestListener = (request, response) => {
    const { pathname, search } = new URL(request.url!, "http://localhost");
    const content = files[pathname.slice(1)];
    if (content === undefined) response.writeHead(404).end();
    else if (/^https?:\S+$/.test(content)) response.writeHead(302, { Location: content + search }).end();
    else response.writeHead(200, { "Content-Type": TYPES[extname(pathname)] ?? "text/plain" }).end(content);
  };
  const server = secure ? createSecureServer(secure, answer) : createServer(answer);
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  const { port } = server.address() as AddressInfo;
  return {
    origin: secure ? `https://localhost:${port}` : `http://127.0.0.1:${port}`,
    stop: () => {
      server.closeAllConnections();
      server.close();
    },
  };
}
