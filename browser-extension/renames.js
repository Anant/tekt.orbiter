// Reads the rename queue Orbiter exposes on the paired loopback channel.
// This file does not claim a rename and does not change a provider page.
// Applying the queue is issue #76. The contract is docs/rename-queue.md.
import { linkUrl } from './orbit.js';

/**
 * @param {number} count
 * @returns {string}
 */
export function renameSummary(count) {
  if (!count) return '';
  if (count === 1) {
    return '1 rename is queued for this browser. Nothing has been renamed yet.';
  }
  return `${count} renames are queued for this browser. Nothing has been renamed yet.`;
}

/**
 * @param {number} port
 * @param {string} token
 */
/** JSON, or `{}` when the body is not JSON. A deadline that fires while the body is read stays a timeout. */
export async function bodyOf(response) {
  try {
    return await response.json();
  } catch (failure) {
    if (failure?.name === 'TimeoutError' || failure?.name === 'AbortError') throw failure;
    return {};
  }
}

export async function queuedRenameCount(port, token) {
  const response = await fetch(await linkUrl(port, '/renames?status=queued'), {
    headers: { Authorization: `Bearer ${token}` },
    // The popup used to wait on this with no deadline, so a quiet bridge held the window shut.
    signal: AbortSignal.timeout(8000),
  });
  const body = await bodyOf(response);
  if (!response.ok) {
    throw new Error(body.error || `Orbiter could not list renames (${response.status}).`);
  }
  if (!Array.isArray(body.renames)) {
    throw new Error('Orbiter returned a rename list Orbiter Link could not read.');
  }
  return body.renames.length;
}
