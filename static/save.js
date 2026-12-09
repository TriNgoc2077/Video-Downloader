// PasteGo: "Lưu vào Ảnh" and "Tải tất cả". An ES module loaded by app.js
// (import()) only when someone taps one of these buttons.
//
// Saving into the Photos app goes through the Web Share API: we download the
// file(s) into memory with fetch(), then hand them to navigator.share(), and
// the phone's share sheet offers "Save video / Save image".
//
// iOS only allows share() right after a tap ("user activation"), and a long
// download uses that up. So it is always two taps, on every device:
//   1. tap → download (progress shown)   2. tap again → share sheet

/** Most we hold in memory for one save (single file or a whole batch). */
const MAX_SAVE_BYTES = 150_000_000;
/** Retries when the server says "too many downloads at once" (429). */
const MAX_BUSY_RETRIES = 3;
/** Pause between files for "Tải lần lượt" (browsers drop bursts). */
const EACH_GAP_MS = 400;

// 1,5 MB in Vietnamese, 1.5 MB in English (the page's <html lang>).
const numberFmt = new Intl.NumberFormat(document.documentElement.lang === 'en' ? 'en-US' : 'vi-VN', { maximumFractionDigits: 1 });
const mb = (bytes) => numberFmt.format(bytes / 1_000_000);

// ------------------------------------------------------------------ fetching

class SaveError extends Error {
  /** @param {string} reason 'expired' | 'busy' | 'too-big' | 'http' */
  constructor(reason, { status = 0, retryAfter = 0 } = {}) {
    super(reason);
    this.reason = reason;
    this.status = status;
    this.retryAfter = retryAfter;
  }
}

/**
 * Download `url` into a File, reporting bytes as they arrive.
 * @param {string} url
 * @param {{signal?: AbortSignal, budget?: number, onBytes?: (got: number, total: number) => void}} opts
 */
async function fetchFile(url, { signal, budget = MAX_SAVE_BYTES, onBytes = () => {} } = {}) {
  const res = await fetch(url, { signal });
  if (res.status === 410) throw new SaveError('expired', { status: 410 });
  if (res.status === 429) {
    const retryAfter = Number.parseInt(res.headers.get('Retry-After') ?? '', 10) || 10;
    throw new SaveError('busy', { status: 429, retryAfter });
  }
  if (res.status === 413) throw new SaveError('too-big', { status: 413 });
  if (!res.ok || !res.body) throw new SaveError('http', { status: res.status });

  // Known for plain files; HD (ffmpeg-joined) videos are streamed without it.
  const total = Number(res.headers.get('Content-Length')) || 0;
  if (total > budget) {
    res.body.cancel();
    throw new SaveError('too-big');
  }
  const reader = res.body.getReader();
  const chunks = [];
  let got = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    got += value.byteLength;
    if (got > budget) {
      reader.cancel();
      throw new SaveError('too-big');
    }
    chunks.push(value);
    onBytes(got, total);
  }
  const type = (res.headers.get('Content-Type') ?? '').split(';')[0] || 'application/octet-stream';
  return new File(chunks, fileName(res.headers.get('Content-Disposition')), { type });
}

/** File name from `Content-Disposition` (our server sends both forms). */
function fileName(disposition) {
  const utf8 = /filename\*=UTF-8''([^;]+)/i.exec(disposition ?? '');
  if (utf8) {
    try {
      return decodeURIComponent(utf8[1]);
    } catch {
      /* fall through to the plain name */
    }
  }
  const plain = /filename="([^"]+)"/i.exec(disposition ?? '');
  return plain ? plain[1] : 'pastego';
}

/**
 * fetchFile for one option of the answer on screen, coping with the two
 * errors that are not the user's problem:
 * - 410: links expired → fresh links once, then the same option again;
 * - 429: too many downloads at once → wait Retry-After, at most 3 times.
 */
async function fetchOption(api, key, opts, onWait = () => {}) {
  let refreshed = false;
  for (let busy = 0; ; ) {
    if (api.isStale() && !refreshed) {
      refreshed = true;
      if (!(await api.refreshLinks())) throw new SaveError('http');
    }
    const url = api.linkFor(key);
    if (!url) throw new SaveError('http');
    try {
      return await fetchFile(url, opts);
    } catch (err) {
      if (err instanceof SaveError && err.reason === 'expired' && !refreshed) {
        refreshed = true;
        if (!(await api.refreshLinks())) throw err;
        continue;
      }
      if (err instanceof SaveError && err.reason === 'busy' && busy < MAX_BUSY_RETRIES) {
        busy += 1;
        onWait(err.retryAfter);
        await sleep(err.retryAfter * 1000, opts.signal);
        continue;
      }
      throw err;
    }
  }
}

function sleep(ms, signal) {
  return new Promise((resolve, reject) => {
    const timer = setTimeout(resolve, ms);
    signal?.addEventListener('abort', () => {
      clearTimeout(timer);
      reject(new DOMException('Aborted', 'AbortError'));
    }, { once: true });
  });
}

/** The option to save into Photos: the first one every phone can play. */
function photoFormatIndex(item) {
  const i = item.formats.findIndex((f) => f.compat === 'universal');
  return i >= 0 ? i : 0;
}

async function share(files) {
  try {
    await navigator.share({ files });
    return 'shared';
  } catch (err) {
    // The person closed the share sheet: not an error.
    if (err?.name === 'AbortError') return 'cancelled';
    throw err;
  }
}

// ------------------------------------------------------------- one file

/** Buttons already busy (a second tap while downloading does nothing). */
const busyButtons = new WeakSet();
/** Button → its downloaded file, waiting for the second tap. */
const readyFiles = new WeakMap();

/**
 * "Lưu vào Ảnh" for the single item of a post.
 * @param {object} api from app.js
 * @param {HTMLButtonElement} button
 * @param {number} itemIndex
 */
export async function saveOne(api, button, itemIndex) {
  const { T } = api;
  if (busyButtons.has(button)) return;
  // Step 2: the file is ready, this tap may open the share sheet.
  if (readyFiles.has(button)) {
    try {
      await share([readyFiles.get(button)]);
    } catch {
      note(button, T.shareUnsupported);
    }
    return;
  }

  const item = api.current()?.data.items.find((it) => it.index === itemIndex);
  if (!item) return;
  const key = `${item.index}:${photoFormatIndex(item)}`;
  const label = button.textContent;
  const progress = progressBar(button);
  busyButtons.add(button);
  button.setAttribute('aria-busy', 'true');
  button.textContent = T.preparingPct.replace('{pct}', '0');
  try {
    const file = await fetchOption(api, key, {
      onBytes(got, total) {
        if (total) {
          const pct = Math.min(99, Math.floor((got / total) * 100));
          button.textContent = T.preparingPct.replace('{pct}', String(pct));
          progress.value = got / total;
        } else {
          button.textContent = T.preparingMb.replace('{mb}', mb(got));
          progress.removeAttribute('value'); // moving bar: size unknown
        }
      },
    });
    if (!navigator.canShare?.({ files: [file] })) {
      button.textContent = label;
      note(button, T.shareUnsupported);
      return;
    }
    readyFiles.set(button, file);
    button.textContent = T.readyToSave;
    button.classList.replace('btn-quiet', 'btn-primary');
    note(button, T.readyHint);
  } catch (err) {
    button.textContent = label;
    note(button, err?.reason === 'too-big' ? T.tooBigForPhotos : T.saveFailed);
  } finally {
    busyButtons.delete(button);
    button.removeAttribute('aria-busy');
    progress.remove();
  }
}

function progressBar(button) {
  const bar = document.createElement('progress');
  bar.className = 'save-progress';
  bar.max = 1;
  bar.value = 0;
  button.after(bar);
  return bar;
}

/** A small line of text under the button (replaced on each call). */
function note(button, text) {
  let el = button.nextElementSibling;
  if (!el?.classList.contains('save-note')) {
    el = document.createElement('p');
    el.className = 'note save-note';
    el.setAttribute('role', 'status');
    button.after(el);
  }
  el.textContent = text;
}

// ------------------------------------------------------------- everything

const sheet = () => document.getElementById('save-all');
let batch = null; // { controller, files }

/** Open the "Tải tất cả" sheet for the answer on screen. */
export function openSaveAll(api) {
  const { T } = api;
  const data = api.current()?.data;
  const dialog = sheet();
  if (!data || !dialog) return;

  const count = data.items.length;
  dialog.querySelector('.sheet-title').textContent = T.saveAll.replace('{n}', String(count));
  const options = dialog.querySelector('.sheet-options');
  const photos = options.querySelector('[data-choice="photos"]');
  const zip = options.querySelector('[data-choice="zip"]');
  photos.hidden = !api.canShareFiles;
  zip.hidden = !data.zip_url;
  // Suggested first: Photos on a phone that can share files, else one by one.
  const phone = matchMedia('(pointer: coarse)').matches;
  const suggested = api.canShareFiles && phone ? photos : options.querySelector('[data-choice="each"]');
  for (const option of options.children) option.classList.toggle('is-suggested', option === suggested);
  options.prepend(suggested);

  resetSheet(dialog);
  dialog.onclick = (e) => {
    const choice = e.target.closest('[data-choice]')?.dataset.choice;
    if (choice === 'photos') savePhotos(api, dialog);
    else if (choice === 'each') downloadEach(api, dialog);
    else if (choice === 'zip') downloadZip(api, dialog);
    else if (e.target.closest('.sheet-close') || e.target === dialog) closeSheet(dialog);
  };
  dialog.onclose = () => batch?.controller.abort();
  dialog.showModal();
}

function resetSheet(dialog) {
  batch?.controller.abort();
  batch = null;
  dialog.querySelector('.sheet-options').hidden = false;
  dialog.querySelector('.sheet-progress').hidden = true;
  const shareBtn = dialog.querySelector('.sheet-share');
  shareBtn.hidden = true;
  shareBtn.onclick = null;
}

function closeSheet(dialog) {
  batch?.controller.abort();
  dialog.close();
}

function status(dialog, text, value) {
  dialog.querySelector('.sheet-options').hidden = true;
  dialog.querySelector('.sheet-progress').hidden = false;
  dialog.querySelector('.sheet-status').textContent = text;
  const bar = dialog.querySelector('progress');
  if (value === null) bar.removeAttribute('value');
  else if (value !== undefined) bar.value = value;
}

/** Every photo/video into memory one after another, then one share sheet. */
async function savePhotos(api, dialog) {
  const { T } = api;
  const data = api.current().data;
  const items = data.items.filter((it) => it.kind !== 'audio' && it.formats.length);
  if (!items.length) return status(dialog, T.noPhotoFiles, 0);

  const controller = new AbortController();
  batch = { controller };
  const files = [];
  let spent = 0;
  try {
    for (const [i, item] of items.entries()) {
      const line = T.batchProgress.replace('{i}', String(i + 1)).replace('{n}', String(items.length));
      status(dialog, line, i / items.length);
      // One at a time: well under MAX_STREAMS_PER_IP, and the budget is shared.
      const file = await fetchOption(
        api,
        `${item.index}:${photoFormatIndex(item)}`,
        {
          signal: controller.signal,
          budget: MAX_SAVE_BYTES - spent,
          onBytes: (got, total) => {
            if (total) status(dialog, line, (i + got / total) / items.length);
          },
        },
        (seconds) => status(dialog, T.waitingSlot.replace('{s}', String(seconds))),
      );
      spent += file.size;
      files.push(file);
    }
  } catch (err) {
    if (err?.name === 'AbortError') return status(dialog, T.cancelled, 0);
    return status(dialog, err?.reason === 'too-big' ? T.batchTooBig : T.saveFailed, 0);
  }

  if (!navigator.canShare?.({ files })) return status(dialog, T.shareUnsupported, 0);
  status(dialog, T.batchReadyHint, 1);
  const shareBtn = dialog.querySelector('.sheet-share');
  shareBtn.textContent = T.batchReady.replace('{n}', String(files.length));
  shareBtn.hidden = false;
  shareBtn.onclick = async () => {
    try {
      if ((await share(files)) === 'shared') closeSheet(dialog);
    } catch {
      status(dialog, T.shareUnsupported, 0);
    }
  };
}

/** Start each download from a link, a little apart. */
async function downloadEach(api, dialog) {
  const { T } = api;
  if (api.isStale() && !(await api.refreshLinks())) return closeSheet(dialog);
  const keys = api.current().data.items
    .filter((it) => it.formats.length)
    .map((it) => `${it.index}:${it.kind === 'audio' ? 0 : photoFormatIndex(it)}`);
  status(dialog, T.eachStarted.replace('{n}', String(keys.length)), 1);
  for (const [i, key] of keys.entries()) {
    const url = api.linkFor(key);
    if (url) clickLink(url);
    if (i < keys.length - 1) await sleep(EACH_GAP_MS);
  }
}

async function downloadZip(api, dialog) {
  if (api.isStale() && !(await api.refreshLinks())) return closeSheet(dialog);
  const url = api.linkFor('zip');
  closeSheet(dialog);
  if (url) clickLink(url);
}

function clickLink(url) {
  const a = document.createElement('a');
  a.href = url;
  a.hidden = true;
  document.body.append(a);
  a.click();
  a.remove();
}
