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

  async function resolve(text) {
    inflight?.abort();
    const controller = new AbortController();
    inflight = controller;
    let timedOut = false;
    const timer = setTimeout(() => {
      timedOut = true;
      controller.abort();
    }, RESOLVE_TIMEOUT_MS);

    setBusy(true);
    try {
      const res = await fetch('/api/resolve', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ url: text }),
        signal: controller.signal,
      });
      const data = await res.json().catch(() => null);
      if (controller !== inflight) return; // a newer paste took over
      setBusy(false);
      if (res.ok && data) showResult(data);
      else showApiError(res, data, text);
    } catch (err) {
      if (controller !== inflight) return;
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

  function setBusy(busy) {
    goBtn.disabled = busy || countdown > 0;
    goBtn.classList.toggle('is-busy', busy);
    goBtn.setAttribute('aria-busy', String(busy));
    goLabel.textContent = busy ? T.busy : idleLabel;
    if (busy) {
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

  function showResult(data) {
    statusBox.replaceChildren();
    const card = clone('tpl-result');
    fill(card, '.got-label', T.gotLink);
    fill(card, '.got-url', displayUrl(data.url));
    fill(card, '.title', data.title);
    fill(card, '.author', data.author); // a @username or a page name, as the platform gives it
    resultBox.replaceChildren(card);
    tip.hidden = true;
  }

  /** "https://www.tiktok.com/@a/video/1" → "tiktok.com/@a/video/1" */
  function displayUrl(url) {
    return String(url ?? '').replace(/^https?:\/\/(www\.)?/, '');
  }
})();
