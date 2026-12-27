// Writes the zips for the test packages of every standard.
//
// Written by hand because ordinary zip tools refuse, or silently repair, the
// entry names that some of the broken packages need.

import { crc32, deflateRawSync, inflateRawSync } from "node:zlib";

const DOS_DATE = ((2026 - 1980) << 9) | (1 << 5) | 1; // 1 January 2026, so builds repeat exactly

export function zip(files, { compress = false } = {}) {
  const locals = [];
  const centrals = [];
  let offset = 0;
  for (const [name, content] of Object.entries(files)) {
    const nameBytes = Buffer.from(name, "utf8");
    const data = Buffer.from(content, "utf8");
    const deflate = compress && data.length > 0;
    const body = deflate ? deflateRawSync(data) : data;

    const shared = Buffer.alloc(26);
    shared.writeUInt16LE(20, 0); // version needed
    shared.writeUInt16LE(/[^\x00-\x7f]/.test(name) ? 0x0800 : 0, 2); // UTF-8 name flag
    shared.writeUInt16LE(deflate ? 8 : 0, 4);
    shared.writeUInt16LE(0, 6); // time
    shared.writeUInt16LE(DOS_DATE, 8);
    shared.writeUInt32LE(crc32(data), 10);
    shared.writeUInt32LE(body.length, 14);
    shared.writeUInt32LE(data.length, 18);
    shared.writeUInt16LE(nameBytes.length, 22);

    const local = Buffer.concat([Buffer.from("PK\x03\x04", "latin1"), shared, nameBytes, body]);
    const tail = Buffer.alloc(14);
    if (name.endsWith("/")) tail.writeUInt32LE(0x10, 6); // directory attribute
    tail.writeUInt32LE(offset, 10);
    centrals.push(Buffer.concat([Buffer.from("PK\x01\x02\x14\x00", "latin1"), shared, tail, nameBytes]));
    locals.push(local);
    offset += local.length;
  }
  const central = Buffer.concat(centrals);
  const end = Buffer.alloc(22);
  end.write("PK\x05\x06", 0, "latin1");
  end.writeUInt16LE(centrals.length, 8);
  end.writeUInt16LE(centrals.length, 10);
  end.writeUInt32LE(central.length, 12);
  end.writeUInt32LE(offset, 16);
  return Buffer.concat([...locals, central, end]);
}

// Compressed bytes can differ between zlib versions, so compressed packages are
// compared after unpacking. Only reads archives written by zip() above.
export function unpack(buffer) {
  const entries = [];
  let at = 0;
  while (buffer.toString("latin1", at, at + 4) === "PK\x03\x04") {
    const packedSize = buffer.readUInt32LE(at + 18);
    const nameLength = buffer.readUInt16LE(at + 26);
    const start = at + 30 + nameLength;
    const body = buffer.subarray(start, start + packedSize);
    const data = buffer.readUInt16LE(at + 8) === 8 ? inflateRawSync(body) : body;
    entries.push([buffer.toString("utf8", at + 30, start), data.toString("utf8")]);
    at = start + packedSize;
  }
  return JSON.stringify(entries);
}
