'use strict';
// PasteGo home page: paste → /api/resolve → result or a clear error.
//
// Rules (docs/phases/phase-2-plan.md):
// - Data from the API is only ever set with textContent / attributes,
//   never innerHTML.
// - No style="" (CSP): classes, `hidden`, or el.style.x (CSSOM) only.
// - All visible text comes from the page (#pg-text JSON, <template>s).

(() => {
  const $ = (id) => document.getElementById(id);
  const form = $('resolve-form');
  if (!form) return;

  const input = $('link-input');
  const goBtn = $('go-btn');
  const goLabel = goBtn.querySelector('.btn-label');
  const pasteBtn = $('paste-btn');
  const statusBox = $('status');
  const resultBox = $('result');
  const tip = $('tip');
  const T = JSON.parse($('pg-text').textContent);
  const idleLabel = goLabel.textContent;

  const RESOLVE_TIMEOUT_MS = 40_000;
  // Cheap local check so obvious junk does not cost a rate-limit token.
  // The real search for the link is done by the server (one source of truth).
  const PLATFORM_HINT = /(instagram\.com|instagr\.am|facebook\.com|fb\.com|fb\.watch|tiktok\.com)/i;

  /** @type {AbortController | null} */
  let inflight = null;
  let countdown = 0;

  const clone = (id) => $(id).content.firstElementChild.cloneNode(true);
  const fill = (root, selector, text) => {
    const el = root.querySelector(selector);
    if (el) el.textContent = text ?? '';
    return el;
  };

  // ---------------------------------------------------------------- input

  // The box grows with its text (CSSOM write: allowed by our CSP).
  const grow = () => {
    input.style.height = 'auto';
    input.style.height = `${input.scrollHeight + 2}px`;
  };
  input.addEventListener('input', grow);

  // Enter submits; Shift+Enter keeps a new line (messages can have several).
  input.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) {
      e.preventDefault();
      form.requestSubmit();
    }
  });

  // Pasting with the keyboard / long-press menu starts right away.
  input.addEventListener('paste', () => {
    setTimeout(() => {
      grow();
      if (PLATFORM_HINT.test(input.value)) form.requestSubmit();
    }, 0);
  });

  // The "Dán" button exists only where the browser can read the clipboard.
  if (navigator.clipboard && typeof navigator.clipboard.readText === 'function') {
    pasteBtn.hidden = false;
    pasteBtn.addEventListener('click', async () => {
      try {
        const text = await navigator.clipboard.readText();
        if (!text) {
          input.focus();
          return;
        }
        input.value = text;
        grow();
        form.requestSubmit();
      } catch {
        showAlert({ title: T.pasteDenied });
        input.focus();
      }
    });
  }

  form.addEventListener('submit', (e) => {
    e.preventDefault();
    if (countdown > 0) return;
    const text = input.value.trim();
    if (!text) {
      showAlert({ title: T.empty });
      input.focus();
      return;
    }
    if (!PLATFORM_HINT.test(text)) {
      showAlert({ title: T.noLink, hint: T.hintLink });
      return;
    }
    resolve(text);
  });

  // ---------------------------------------------------------------- resolve

  /**
   * Ask the server about `text`; show the result or an error.
   * `refreshing`: the card stays on screen while new links are fetched.
   * @returns {Promise<boolean>} true when a result is shown
   */
  async function resolve(text, { refreshing = false } = {}) {
    inflight?.abort();
    const controller = new AbortController();
    inflight = controller;
    let timedOut = false;
    const timer = setTimeout(() => {
      timedOut = true;
      controller.abort();
    }, RESOLVE_TIMEOUT_MS);

    setBusy(true, refreshing);
    try {
      const res = await fetch('/api/resolve', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ url: text }),
        signal: controller.signal,
      });
      const data = await res.json().catch(() => null);
      if (controller !== inflight) return false; // a newer paste took over
      setBusy(false);
      if (res.ok && data) {
        showResult(data, text);
        return true;
      }
      showApiError(res, data, text);
    } catch (err) {
      if (controller !== inflight) return false;
      setBusy(false);
      if (timedOut) {
        showAlert({ title: T.timeout, hint: T.hintRetry, retry: () => resolve(text) });
      } else if (err.name !== 'AbortError') {
        showAlert({ title: T.offline, hint: T.hintOffline, retry: () => resolve(text) });
      }
    } finally {
      clearTimeout(timer);
      if (controller === inflight) inflight = null;
    }
    return false;
  }

  function showApiError(res, data, text) {
    const code = data?.error?.code;
    const title = data?.error?.message || T.unknown;
    switch (code) {
      case 'RATE_LIMITED': {
        const seconds = Number.parseInt(res.headers.get('Retry-After') ?? '', 10);
        startCountdown(title, Number.isFinite(seconds) && seconds > 0 ? seconds : 30);
        return;
      }
      case 'INVALID_URL':
      case 'NO_LINK_FOUND':
        showAlert({ title, hint: T.hintLink });
        return;
      case 'UNSUPPORTED_PLATFORM':
        showAlert({ title, hint: T.hintPlatform });
        return;
      case 'PRIVATE_OR_LOGIN_REQUIRED':
        showAlert({ title, hint: T.hintPrivate });
        return;
      case 'NOT_FOUND':
        showAlert({ title });
        return;
      default:
        // 5xx, UPSTREAM_BLOCKED, TIMEOUT, BUSY…: worth another try.
        showAlert({ title, hint: T.hintRetry, retry: () => resolve(text) });
    }
  }

  // ---------------------------------------------------------------- states

  function setBusy(busy, refreshing = false) {
    goBtn.disabled = busy || countdown > 0;
    goBtn.classList.toggle('is-busy', busy);
    goBtn.setAttribute('aria-busy', String(busy));
    goLabel.textContent = busy ? (refreshing ? T.refreshing : T.busy) : idleLabel;
    resultBox.classList.toggle('is-refreshing', busy && refreshing);
    if (busy && refreshing) {
      statusBox.replaceChildren();
    } else if (busy) {
      statusBox.replaceChildren();
      resultBox.replaceChildren(clone('tpl-skeleton'));
    } else if (resultBox.querySelector('.skel')) {
      resultBox.replaceChildren();
    }
  }

  /**
   * @param {{title: string, hint?: string, retry?: () => void}} alert
   * @returns {HTMLElement}
   */
  function showAlert({ title, hint = '', retry }) {
    const box = clone('tpl-alert');
    fill(box, '.alert-title', title);
    fill(box, '.alert-hint', hint).hidden = !hint;
    if (retry) {
      const action = box.querySelector('.alert-action');
      action.textContent = T.retry;
      action.hidden = false;
      action.addEventListener('click', retry, { once: true });
    }
    resultBox.replaceChildren();
    statusBox.replaceChildren(box);
    tip.hidden = false;
    return box;
  }

  function startCountdown(title, seconds) {
    countdown = seconds;
    const box = showAlert({ title, hint: T.waitSeconds.replace('{n}', String(seconds)) });
    const hint = box.querySelector('.alert-hint');
    goBtn.disabled = true;
    const tick = setInterval(() => {
      countdown -= 1;
      if (countdown > 0) {
        hint.textContent = T.waitSeconds.replace('{n}', String(countdown));
        return;
      }
      clearInterval(tick);
      hint.textContent = T.waitDone;
      goBtn.disabled = false;
    }, 1000);
  }

  // ---------------------------------------------------------------- result

  /** The answer on screen, to refresh its links before they expire. */
  let current = null;
  // Download links live `expires_in` seconds; refresh a little before that.
  const REFRESH_MARGIN_S = 5 * 60;

  function showResult(data, text) {
    current = { data, text, receivedAt: Date.now() };
    statusBox.replaceChildren();
    resultBox.replaceChildren(buildCard(data));
    tip.hidden = true;
  }

  function buildCard(data) {
    const card = clone('tpl-result');
    fill(card, '.got-label', T.gotLink);
    fill(card, '.got-url', displayUrl(data.url));
    fill(card, '.title', data.title);
    // A @username or a page name, as the platform gives it.
    fill(card, '.author', data.author);

    const items = data.items ?? [];
    const visual = items.filter((it) => it.kind !== 'audio');
    const audio = items.filter((it) => it.kind === 'audio');
    const single = items.length === 1;
    const actions = card.querySelector('.actions');

    if (single) {
      const item = items[0];
      setThumb(card.querySelector('.media .thumb'), item.thumbnail_url);
      fill(card, '.kind', kindName(item.kind));
      if (item.kind === 'video' && data.duration) fill(card, '.dur', formatDuration(data.duration));
      const [main, ...others] = item.formats ?? [];
      if (main) actions.append(mainButton(item, main, 0));
      if (others.length) {
        const list = card.querySelector('.formats');
        others.forEach((f, i) => list.append(formatRow(item, f, i + 1)));
        card.querySelector('.more').hidden = false;
      }
    } else {
      card.querySelector('.media .thumb').remove();
      fill(card, '.kind', countLabel(visual));
      const grid = card.querySelector('.grid');
      const seen = { video: 0, image: 0 };
      for (const item of visual) {
        seen[item.kind] = (seen[item.kind] ?? 0) + 1;
        grid.append(tile(item, seen[item.kind]));
      }
      grid.hidden = visual.length === 0;
      grid.classList.toggle('grid-many', visual.length > 2);
      if (data.zip_url) {
        const zip = link('btn btn-primary', data.zip_url, 'zip');
        zip.textContent = T.zipAll.replace('{n}', String(visual.length + audio.length));
        actions.append(zip);
      }
    }
    for (const item of audio) {
      if (single) break; // a lone MP3 already has the main button
      const row = clone('tpl-audio');
      fill(row, '.audio-name', T.bgMusic);
      const a = row.querySelector('.audio-dl');
      setDownload(a, item, 0);
      a.textContent = T.dlAudio;
      card.querySelector('.extras').append(row);
    }
    return card;
  }

  function mainButton(item, format, i) {
    const a = link('btn btn-primary', format.download_url, `${item.index}:${i}`);
    const name = item.kind === 'video' ? T.dlVideo.replace('{label}', format.label)
      : item.kind === 'image' ? T.dlImage : T.dlAudio;
    a.textContent = name;
    const size = formatSize(format.filesize);
    if (size) {
      const span = document.createElement('span');
      span.className = 'size';
      span.textContent = ` (${size})`;
      a.append(span);
    }
    if (format.compat === 'limited' || (item.kind === 'video' && !format.has_audio)) {
      const wrap = document.createElement('div');
      wrap.className = 'main-dl';
      const note = document.createElement('p');
      note.className = 'note';
      note.textContent = notes(item, format).join(' ');
      wrap.append(a, note);
      return wrap;
    }
    return a;
  }

  function formatRow(item, format, i) {
    const row = clone('tpl-format');
    const a = row.querySelector('.format-link');
    setDownload(a, item, i);
    fill(row, '.format-name', item.kind === 'video' ? T.dlVideo.replace('{label}', format.label) : format.label);
    const size = formatSize(format.filesize);
    fill(row, '.format-size', size ? `(${size})` : '');
    const text = notes(item, format).join(' ');
    if (text) fill(row, '.note', text).hidden = false;
    return row;
  }

  function notes(item, format) {
    const out = [];
    if (format.compat === 'limited') out.push(T.compatNote);
    if (item.kind === 'video' && !format.has_audio) out.push(capitalize(T.noSound) + '.');
    return out;
  }

  function tile(item, n) {
    const el = clone('tpl-tile');
    setThumb(el.querySelector('.thumb'), item.thumbnail_url);
    if (item.kind === 'video') fill(el, '.tile-kind', T.kindVideo);
    else el.querySelector('.tile-kind').remove();
    const a = el.querySelector('.tile-dl');
    setDownload(a, item, 0);
    fill(el, '.tile-dl-label', T.dlTile);
    fill(el, '.tile-name', ` ${T.tileName.replace('{kind}', kindName(item.kind)).replace('{n}', String(n))}`);
    return el;
  }

  function setThumb(box, url) {
    const img = box.querySelector('img');
    if (!url) {
      img.remove();
      return;
    }
    img.addEventListener('error', () => img.remove(), { once: true });
    img.src = url; // an https CDN URL from our API; CSP img-src lists the CDNs
  }

  function setDownload(a, item, formatIndex) {
    a.href = item.formats[formatIndex].download_url;
    a.dataset.dl = `${item.index}:${formatIndex}`;
  }

  function link(className, href, key) {
    const a = document.createElement('a');
    a.className = className;
    a.href = href;
    a.dataset.dl = key;
    return a;
  }

  // Links expire (token TTL). A tap on an old one first fetches fresh links
  // (a full analysis: the server cache is gone by then), then follows the
  // same option in the new answer. The server also answers expired links
  // opened directly with a readable page, so this is the friendly path.
  resultBox.addEventListener('click', async (e) => {
    const a = e.target.closest('a[data-dl]');
    if (!a || !current) return;
    const ageS = (Date.now() - current.receivedAt) / 1000;
    if (ageS < (current.data.expires_in ?? 0) - REFRESH_MARGIN_S) return;
    e.preventDefault();
    const fresh = await resolve(current.text, { refreshing: true });
    const again = fresh && resultBox.querySelector(`a[data-dl="${CSS.escape(a.dataset.dl)}"]`);
    again?.click();
  });

  /** "https://www.tiktok.com/@a/video/1" → "tiktok.com/@a/video/1" */
  function displayUrl(url) {
    return String(url ?? '').replace(/^https?:\/\/(www\.)?/, '');
  }

  function kindName(kind) {
    return { video: T.kindVideo, image: T.kindImage, audio: T.kindAudio }[kind] ?? '';
  }

  function countLabel(items) {
    const videos = items.filter((it) => it.kind === 'video').length;
    const images = items.length - videos;
    return [
      images ? T.countImage.replace('{n}', String(images)) : '',
      videos ? T.countVideo.replace('{n}', String(videos)) : '',
    ].filter(Boolean).join(', ');
  }

  const numberVi = new Intl.NumberFormat('vi-VN', { maximumFractionDigits: 1 });
  function formatSize(bytes) {
    if (!bytes) return '';
    if (bytes < 1_000_000) return `${Math.max(1, Math.round(bytes / 1000))} KB`;
    return `${numberVi.format(bytes / 1_000_000)} MB`;
  }

  function formatDuration(seconds) {
    const s = Math.round(seconds);
    const h = Math.floor(s / 3600);
    const m = Math.floor((s % 3600) / 60);
    const ss = String(s % 60).padStart(2, '0');
    return h ? `${h}:${String(m).padStart(2, '0')}:${ss}` : `${m}:${ss}`;
  }

  function capitalize(text) {
    return text.charAt(0).toUpperCase() + text.slice(1);
  }
})();
