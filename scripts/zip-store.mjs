// Stored-or-deflated ZIP with no external zip binary. Chrome, Edge, and Firefox
// all read this framing. Entries are deflated with Node's zlib so Windows CI,
// which has no Info-ZIP `zip` on PATH, builds the same archives as Linux and macOS.
import { crc32, deflateRawSync, inflateRawSync } from 'node:zlib';

const LOCAL = 0x04034b50;
const CENTRAL = 0x02014b50;
const EOCD = 0x06054b50;
const UTF8 = 0x0800;
const METHOD = 8;
const VERSION = 20;
// Fixed DOS stamp so two packs of the same bytes match. 2026-01-01 00:00.
const DOS_TIME = 0;
const DOS_DATE = ((2026 - 1980) << 9) | (1 << 5) | 1;

function entryName(name) {
  const cleaned = String(name).replaceAll('\\', '/');
  const parts = cleaned.split('/');
  if (!cleaned || cleaned.startsWith('/') || parts.some(part => part === '' || part === '.' || part === '..')) {
    throw Error(`Zip entry name is not a relative path: ${name}`);
  }
  return cleaned;
}

/** @param {{ name: string, data: Buffer | string }[]} entries */
export function writeZip(entries) {
  if (!Array.isArray(entries) || entries.length === 0) throw Error('A zip needs at least one entry.');
  if (entries.length > 0xffff) throw Error('A zip cannot hold more than 65535 entries.');
  const locals = [];
  const centrals = [];
  let offset = 0;
  for (const entry of entries) {
    const name = entryName(entry.name);
    const raw = Buffer.isBuffer(entry.data) ? entry.data : Buffer.from(entry.data);
    const nameBuf = Buffer.from(name, 'utf8');
    if (nameBuf.length > 0xffff) throw Error(`Zip entry name is too long: ${name}`);
    const compressed = deflateRawSync(raw);
    const sum = crc32(raw) >>> 0;
    const local = Buffer.alloc(30);
    local.writeUInt32LE(LOCAL, 0);
    local.writeUInt16LE(VERSION, 4);
    local.writeUInt16LE(UTF8, 6);
    local.writeUInt16LE(METHOD, 8);
    local.writeUInt16LE(DOS_TIME, 10);
    local.writeUInt16LE(DOS_DATE, 12);
    local.writeUInt32LE(sum, 14);
    local.writeUInt32LE(compressed.length, 18);
    local.writeUInt32LE(raw.length, 22);
    local.writeUInt16LE(nameBuf.length, 26);
    local.writeUInt16LE(0, 28);
    const chunk = Buffer.concat([local, nameBuf, compressed]);
    locals.push(chunk);
    const central = Buffer.alloc(46);
    central.writeUInt32LE(CENTRAL, 0);
    central.writeUInt16LE(VERSION, 4);
    central.writeUInt16LE(VERSION, 6);
    central.writeUInt16LE(UTF8, 8);
    central.writeUInt16LE(METHOD, 10);
    central.writeUInt16LE(DOS_TIME, 12);
    central.writeUInt16LE(DOS_DATE, 14);
    central.writeUInt32LE(sum, 16);
    central.writeUInt32LE(compressed.length, 20);
    central.writeUInt32LE(raw.length, 24);
    central.writeUInt16LE(nameBuf.length, 28);
    central.writeUInt16LE(0, 30);
    central.writeUInt16LE(0, 32);
    central.writeUInt16LE(0, 34);
    central.writeUInt16LE(0, 36);
    central.writeUInt32LE(0, 38);
    central.writeUInt32LE(offset, 42);
    centrals.push(Buffer.concat([central, nameBuf]));
    offset += chunk.length;
  }
  const directory = Buffer.concat(centrals);
  const end = Buffer.alloc(22);
  end.writeUInt32LE(EOCD, 0);
  end.writeUInt16LE(0, 4);
  end.writeUInt16LE(0, 6);
  end.writeUInt16LE(entries.length, 8);
  end.writeUInt16LE(entries.length, 10);
  end.writeUInt32LE(directory.length, 12);
  end.writeUInt32LE(offset, 16);
  end.writeUInt16LE(0, 20);
  return Buffer.concat([...locals, directory, end]);
}

/** @returns {Map<string, Buffer>} */
export function readZip(buffer) {
  const buf = Buffer.isBuffer(buffer) ? buffer : Buffer.from(buffer);
  if (buf.length < 22) throw Error('Zip is too short to contain an archive.');
  let eocd = -1;
  const scan = Math.max(0, buf.length - 22 - 0xffff);
  for (let i = buf.length - 22; i >= scan; i -= 1) {
    if (buf.readUInt32LE(i) === EOCD) {
      eocd = i;
      break;
    }
  }
  if (eocd < 0) throw Error('Zip has no end-of-central-directory record.');
  const count = buf.readUInt16LE(eocd + 10);
  const directorySize = buf.readUInt32LE(eocd + 12);
  const directoryOffset = buf.readUInt32LE(eocd + 16);
  if (directoryOffset + directorySize > buf.length) throw Error('Zip central directory runs past the end of the file.');
  const files = new Map();
  let pos = directoryOffset;
  for (let n = 0; n < count; n += 1) {
    if (pos + 46 > directoryOffset + directorySize || buf.readUInt32LE(pos) !== CENTRAL) {
      throw Error('Zip central directory is truncated.');
    }
    const method = buf.readUInt16LE(pos + 10);
    const compressedSize = buf.readUInt32LE(pos + 20);
    const nameLength = buf.readUInt16LE(pos + 28);
    const extraLength = buf.readUInt16LE(pos + 30);
    const commentLength = buf.readUInt16LE(pos + 32);
    const localOffset = buf.readUInt32LE(pos + 42);
    const name = buf.subarray(pos + 46, pos + 46 + nameLength).toString('utf8');
    pos += 46 + nameLength + extraLength + commentLength;
    if (localOffset + 30 > buf.length || buf.readUInt32LE(localOffset) !== LOCAL) {
      throw Error(`Zip entry ${name} has no local header.`);
    }
    const localNameLength = buf.readUInt16LE(localOffset + 26);
    const localExtraLength = buf.readUInt16LE(localOffset + 28);
    const dataStart = localOffset + 30 + localNameLength + localExtraLength;
    const compressed = buf.subarray(dataStart, dataStart + compressedSize);
    if (dataStart + compressedSize > buf.length) throw Error(`Zip entry ${name} runs past the end of the file.`);
    let data;
    if (method === 0) data = Buffer.from(compressed);
    else if (method === 8) data = inflateRawSync(compressed);
    else throw Error(`Zip entry ${name} uses compression method ${method}, which this reader does not unpack.`);
    files.set(name, data);
  }
  if (pos !== directoryOffset + directorySize) throw Error('Zip central directory size does not match its entries.');
  return files;
}
