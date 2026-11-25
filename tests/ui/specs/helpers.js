// Shared test helpers: mocked API + CDN, CSP violation guard, sample responses.
const { expect } = require('@playwright/test');

/** 1×1 PNG, served for every thumbnail. */
const PNG = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=',
  'base64',
);

const TT_VIDEO_URL = 'https://www.tiktok.com/@meo.cam/video/7658861391901740308';

/** A /api/resolve answer shaped like src/routes/api.rs `ResolveResponse`. */
function videoResponse(overrides = {}) {
  return {
    url: TT_VIDEO_URL,
    platform: 'tiktok',
    id: '7658861391901740308',
    title: 'Mèo nhà mình học nhảy theo nhạc 😹 #fyp',
    author: 'meo.cam',
    duration: 42.4,
    items: [
      {
        index: 0,
        kind: 'video',
        thumbnail_url: 'https://p16-sign.tiktokcdn.com/thumb.jpeg',
        formats: [
          { label: '540p', ext: 'mp4', resolution: 576, filesize: 6_100_000, has_audio: true, compat: 'universal', download_url: '/dl/tok-540' },
          { label: '1080p', ext: 'mp4', resolution: 1080, filesize: null, has_audio: true, compat: 'limited', download_url: '/dl/tok-1080' },
        ],
      },
    ],
    expires_in: 3600,
    ...overrides,
  };
}

/** TikTok slideshow: 3 photos + background music, with a ZIP. */
function slideshowResponse() {
  const photo = (i) => ({
    index: i,
    kind: 'image',
    thumbnail_url: `https://p16-sign.tiktokcdn.com/photo-${i}.jpeg`,
    formats: [{ label: 'Ảnh', ext: 'jpg', resolution: 1440, filesize: 400_000 + i, has_audio: false, compat: 'universal', download_url: `/dl/photo-${i}` }],
  });
  return {
    url: 'https://www.tiktok.com/@i_miss.h/photo/7665534225449241877',
    platform: 'tiktok',
    id: '7665534225449241877',
    title: 'Đà Lạt mùa này',
    author: 'i_miss.h',
    duration: null,
    items: [
      photo(0),
      photo(1),
      photo(2),
      {
        index: 3,
        kind: 'audio',
        thumbnail_url: null,
        formats: [{ label: 'MP3', ext: 'mp3', resolution: null, filesize: 900_000, has_audio: true, compat: 'universal', download_url: '/dl/audio-3' }],
      },
    ],
    zip_url: '/zip/tok-zip',
    expires_in: 3600,
  };
}

/**
 * Mock /api/resolve. `answer` is either a response body (200) or a function
 * `(body) => ({status, json, headers})`. Returns the list of request bodies.
 */
async function mockResolve(page, answer) {
  const bodies = [];
  await page.route('**/api/resolve', async (route) => {
    const body = route.request().postDataJSON();
    bodies.push(body);
    const reply = typeof answer === 'function' ? await answer(body, bodies.length) : { json: answer };
    if (reply.abort) return route.abort(reply.abort);
    await route.fulfill({
      status: reply.status ?? 200,
      headers: reply.headers ?? {},
      contentType: 'application/json',
      body: JSON.stringify(reply.json),
    });
  });
  return bodies;
}

/** Answer like the server's AppError. */
function apiError(status, code, message, headers = {}) {
  return { status, headers, json: { error: { code, message } } };
}

/** Serve every CDN thumbnail with a tiny PNG (tests never leave localhost). */
async function mockCdn(page) {
  await page.route(/^https:\/\/[^/]*(tiktokcdn|fbcdn|cdninstagram)[^/]*\//, (route) =>
    route.fulfill({ status: 200, contentType: 'image/png', body: PNG }),
  );
}

/**
 * Record CSP violations; call the returned function at the end of a test.
 * The listener is added before any page script runs.
 */
async function cspGuard(page) {
  await page.addInitScript(() => {
    window.__csp = [];
    document.addEventListener('securitypolicyviolation', (e) => {
      window.__csp.push(`${e.violatedDirective} ${e.blockedURI}`);
    });
  });
  return async () => {
    const violations = await page.evaluate(() => window.__csp);
    expect(violations, 'CSP violations').toEqual([]);
  };
}

/** Open the home page with the API and CDN mocked. */
async function openHome(page, answer = videoResponse()) {
  const checkCsp = await cspGuard(page);
  await mockCdn(page);
  const bodies = await mockResolve(page, answer);
  await page.goto('/');
  return { bodies, checkCsp };
}

async function paste(page, text) {
  await page.locator('#link-input').fill(text);
  await page.locator('#go-btn').click();
}

module.exports = {
  PNG,
  TT_VIDEO_URL,
  videoResponse,
  slideshowResponse,
  mockResolve,
  mockCdn,
  apiError,
  cspGuard,
  openHome,
  paste,
};
