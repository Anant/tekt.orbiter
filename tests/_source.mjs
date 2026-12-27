import { readFileSync } from 'node:fs';

/** A file of this repository as text, with the line ends it was written with. A Windows checkout can hand
 *  it over with CRLF, and a test that looks for whole lines would then find none. */
export const readSource = path => readFileSync(path instanceof URL ? path : new URL(`../${path}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');
