// M13: "Lưu vào Ảnh" (Web Share, two taps) and "Tải tất cả".
const { test, expect } = require('@playwright/test');
const { openHome, paste, videoResponse, slideshowResponse, TT_VIDEO_URL } = require('./helpers');

/** Pretend the browser can share files; record what gets shared. */
async function fakeShare(page, { canShare = true } = {}) {
  await page.addInitScript((can) => {
    window.__shared = [];
    if (!can) {
      delete Navigator.prototype.canShare;
      delete Navigator.prototype.share;
      return;
    }
    Navigator.prototype.canShare = (data) => Boolean(data?.files?.length);
    Navigator.prototype.share = async (data) => {
      window.__shared.push(data.files.map((f) => ({ name: f.name, type: f.type, size: f.size })));
    };
  }, canShare);
}

/**
 * Serve /dl and /zip. `plan(path, n)` may return {status, headers} to fail
 * the n-th request for a path. Records order and the most downloads at once.
 */
async function serveFiles(page, plan = () => null) {
  const log = { asked: [], maxAtOnce: 0 };
  let running = 0;
  const seen = {};
  await page.route(/\/(dl|zip)\//, async (route) => {
    const path = new URL(route.request().url()).pathname;
    log.asked.push(path);
    seen[path] = (seen[path] ?? 0) + 1;
    const fail = plan(path, seen[path]);
    if (fail) {
      return route.fulfill({ status: fail.status, headers: fail.headers ?? {}, contentType: 'application/json', body: '{"error":{"code":"X","message":"x"}}' });
    }
    running += 1;
    log.maxAtOnce = Math.max(log.maxAtOnce, running);
    await new Promise((r) => setTimeout(r, 30));
    running -= 1;
    const isPhoto = path.includes('photo');
    await route.fulfill({
      status: 200,
      contentType: isPhoto ? 'image/jpeg' : path.includes('audio') ? 'audio/mpeg' : 'video/mp4',
      headers: {
        'Content-Disposition': `attachment; filename="file.bin"; filename*=UTF-8''${encodeURIComponent(`Đà Lạt ${path.split('/').pop()}`)}`,
      },
      body: Buffer.alloc(isPhoto ? 2000 : 5000, 1),
    });
  });
  return log;
}

/** Slideshow answers whose links carry the answer number: /dl/photo-0-v2 … */
const versioned = (_body, n) => {
  const data = slideshowResponse();
  for (const item of data.items) for (const f of item.formats) f.download_url += `-v${n}`;
  return { json: data };
};

const shared = (page) => page.evaluate(() => window.__shared);

test('one video: first tap downloads, second tap opens the share sheet', async ({ page }) => {
  await fakeShare(page);
  const { checkCsp } = await openHome(page);
  const log = await serveFiles(page);
  await paste(page, TT_VIDEO_URL);

  const save = page.locator('.save-one');
  await expect(save).toHaveText('Lưu vào Ảnh');
  await save.click();
  await expect(save).toHaveText('Bấm để lưu vào Ảnh');
  expect(await shared(page)).toEqual([]);
  await save.click();
  await expect.poll(() => shared(page)).toEqual([[{ name: 'Đà Lạt tok-540', type: 'video/mp4', size: 5000 }]]);
  expect(log.asked).toEqual(['/dl/tok-540']); // the option every phone plays
  await checkCsp();
});

test('no Web Share with files: no "Lưu vào Ảnh" and no Photos option', async ({ page }) => {
  await fakeShare(page, { canShare: false });
  await openHome(page, slideshowResponse());
  await paste(page, 'https://www.tiktok.com/@i_miss.h/photo/1');
  await expect(page.locator('.result')).toBeVisible();
  await expect(page.locator('.save-one')).toHaveCount(0);
  await page.locator('.save-all-btn').click();
  await expect(page.locator('[data-choice="photos"]')).toBeHidden();
  await expect(page.locator('[data-choice="each"]')).toHaveClass(/is-suggested/);
});

test('save all to Photos: one file at a time, music left out, one share', async ({ page }) => {
  await fakeShare(page);
  await openHome(page, slideshowResponse());
  const log = await serveFiles(page);
  await paste(page, 'https://www.tiktok.com/@i_miss.h/photo/1');
  await page.locator('.save-all-btn').click();
  await page.locator('[data-choice="photos"]').click();

  const shareBtn = page.locator('.sheet-share');
  await expect(shareBtn).toHaveText('Lưu 3 file vào Ảnh');
  await shareBtn.click();
  await expect.poll(() => shared(page)).toHaveLength(1);
  const [files] = await shared(page);
  expect(files.map((f) => f.type)).toEqual(['image/jpeg', 'image/jpeg', 'image/jpeg']);
  expect(log.asked).toEqual(['/dl/photo-0', '/dl/photo-1', '/dl/photo-2']);
  expect(log.maxAtOnce).toBe(1);
  await expect(page.locator('#save-all')).not.toBeVisible();
});

test('expired links in the middle of a batch: refreshed once, then it goes on', async ({ page }) => {
  await fakeShare(page);
  const { bodies } = await openHome(page, versioned);
  const log = await serveFiles(page, (path) => (path === '/dl/photo-1-v1' ? { status: 410 } : null));
  await paste(page, 'https://www.tiktok.com/@i_miss.h/photo/1');
  await page.locator('.save-all-btn').click();
  await page.locator('[data-choice="photos"]').click();

  await expect(page.locator('.sheet-share')).toHaveText('Lưu 3 file vào Ảnh');
  expect(log.asked).toEqual(['/dl/photo-0-v1', '/dl/photo-1-v1', '/dl/photo-1-v2', '/dl/photo-2-v2']);
  expect(bodies).toHaveLength(2);
  // The card's own links were swapped too.
  await page.locator('.sheet-close').click();
  await expect(page.locator('.tile').first().locator('a')).toHaveAttribute('href', '/dl/photo-0-v2');
});

test('too many downloads at once: waits for Retry-After, then retries', async ({ page }) => {
  await fakeShare(page);
  await openHome(page, slideshowResponse());
  const log = await serveFiles(page, (path, n) =>
    path === '/dl/photo-0' && n === 1 ? { status: 429, headers: { 'Retry-After': '1' } } : null,
  );
  await paste(page, 'https://www.tiktok.com/@i_miss.h/photo/1');
  await page.locator('.save-all-btn').click();
  await page.locator('[data-choice="photos"]').click();
  await expect(page.locator('.sheet-status')).toHaveText(/chờ 1 giây/);
  await expect(page.locator('.sheet-share')).toHaveText('Lưu 3 file vào Ảnh', { timeout: 5000 });
  expect(log.asked.filter((p) => p === '/dl/photo-0')).toHaveLength(2);
});

test('closing the sheet cancels the batch', async ({ page }) => {
  await fakeShare(page);
  await openHome(page, slideshowResponse());
  await serveFiles(page, () => null);
  await paste(page, 'https://www.tiktok.com/@i_miss.h/photo/1');
  await page.locator('.save-all-btn').click();
  await page.locator('[data-choice="photos"]').click();
  await page.locator('.sheet-close').click();
  await page.waitForTimeout(300);
  expect(await shared(page)).toEqual([]);
  // Opening it again starts from the choices.
  await page.locator('.save-all-btn').click();
  await expect(page.locator('.sheet-options')).toBeVisible();
});

test('"Tải lần lượt" starts every download, music included', async ({ page }) => {
  await fakeShare(page, { canShare: false });
  await openHome(page, slideshowResponse());
  const log = await serveFiles(page);
  await paste(page, 'https://www.tiktok.com/@i_miss.h/photo/1');
  await page.locator('.save-all-btn').click();
  await page.locator('[data-choice="each"]').click();
  await expect.poll(() => log.asked, { timeout: 5000 }).toEqual(['/dl/photo-0', '/dl/photo-1', '/dl/photo-2', '/dl/audio-3']);
});

test('ZIP option downloads the ZIP', async ({ page }) => {
  await openHome(page, slideshowResponse());
  const log = await serveFiles(page);
  await paste(page, 'https://www.tiktok.com/@i_miss.h/photo/1');
  await page.locator('.save-all-btn').click();
  await page.locator('[data-choice="zip"]').click();
  await expect.poll(() => log.asked).toEqual(['/zip/tok-zip']);
});

test('a video too big for memory is refused with advice', async ({ page }) => {
  await fakeShare(page);
  await openHome(page);
  await page.route(/\/dl\//, (route) =>
    route.fulfill({ status: 200, contentType: 'video/mp4', headers: { 'Content-Length': '200000000' }, body: 'x' }),
  );
  await paste(page, TT_VIDEO_URL);
  await page.locator('.save-one').click();
  await expect(page.locator('.save-note')).toHaveText(/150 MB/);
  await expect(page.locator('.save-one')).toHaveText('Lưu vào Ảnh');
});

test('Vietnamese file names survive (filename*)', async ({ page }) => {
  await fakeShare(page);
  await openHome(page, videoResponse());
  await serveFiles(page);
  await paste(page, TT_VIDEO_URL);
  await page.locator('.save-one').click();
  await expect(page.locator('.save-one')).toHaveText('Bấm để lưu vào Ảnh');
  await page.locator('.save-one').click();
  await expect.poll(() => shared(page)).toEqual([[expect.objectContaining({ name: 'Đà Lạt tok-540' })]]);
});
