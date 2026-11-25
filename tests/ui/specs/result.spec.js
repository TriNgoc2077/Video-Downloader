// M12: result cards and single-file downloads.
const { test, expect } = require('@playwright/test');
const { openHome, paste, videoResponse, slideshowResponse, TT_VIDEO_URL } = require('./helpers');

/** Answer every /dl and /zip request with a tiny file; return the paths asked for. */
async function mockDownloads(page) {
  const asked = [];
  await page.route(/\/(dl|zip)\//, (route) => {
    asked.push(new URL(route.request().url()).pathname);
    route.fulfill({
      status: 200,
      contentType: 'video/mp4',
      headers: { 'Content-Disposition': 'attachment; filename="x.mp4"' },
      body: 'x',
    });
  });
  return asked;
}

test('a video shows thumbnail, duration, main button and other qualities', async ({ page }) => {
  const { checkCsp } = await openHome(page);
  await paste(page, TT_VIDEO_URL);

  const card = page.locator('.result');
  await expect(card.locator('.media .thumb img')).toHaveAttribute('src', /tiktokcdn\.com/);
  await expect(card.locator('.media .thumb img')).toHaveAttribute('referrerpolicy', 'no-referrer');
  await expect(card.locator('.dur')).toHaveText('0:42');
  await expect(card.locator('.kind')).toHaveText('Video');

  const main = card.locator('.actions a.btn-primary');
  await expect(main).toHaveText('Tải video 540p (6,1 MB)');
  await expect(main).toHaveAttribute('href', '/dl/tok-540');

  await card.locator('.more summary').click();
  const other = card.locator('.formats li');
  await expect(other).toHaveCount(1);
  await expect(other.locator('a')).toHaveAttribute('href', '/dl/tok-1080');
  await expect(other.locator('.note')).toHaveText(/iPhone đời cũ/);
  await checkCsp();
});

test('a slideshow shows a grid, the music and a ZIP', async ({ page }) => {
  await openHome(page, slideshowResponse());
  await paste(page, 'https://www.tiktok.com/@i_miss.h/photo/7665534225449241877');

  const card = page.locator('.result');
  await expect(card.locator('.kind')).toHaveText('3 ảnh');
  await expect(card.locator('.tile')).toHaveCount(3);
  await expect(card.locator('.tile').nth(1).locator('a')).toHaveAttribute('href', '/dl/photo-1');
  await expect(card.locator('.tile').nth(1).locator('a')).toHaveAccessibleName(/Tải\s+Ảnh 2/);
  await expect(card.locator('.audio-dl')).toHaveAttribute('href', '/dl/audio-3');
  await expect(card.locator('a[href="/zip/tok-zip"]')).toHaveText('Tải tất cả (4 file, ZIP)');
  await expect(card.locator('.more')).toBeHidden();
});

test('a missing thumbnail falls back to the gradient box', async ({ page }) => {
  await openHome(page);
  await page.unroute(/^https:\/\/[^/]*(tiktokcdn|fbcdn|cdninstagram)[^/]*\//);
  await page.route(/tiktokcdn/, (route) => route.fulfill({ status: 403, body: '' }));
  await paste(page, TT_VIDEO_URL);
  await expect(page.locator('.result .media .thumb')).toBeVisible();
  await expect(page.locator('.result .media .thumb img')).toHaveCount(0);
});

test('a fresh link is followed directly', async ({ page }) => {
  const { bodies } = await openHome(page);
  const asked = await mockDownloads(page);
  await paste(page, TT_VIDEO_URL);
  await page.locator('.actions a.btn-primary').click();
  await expect.poll(() => asked).toEqual(['/dl/tok-540']);
  expect(bodies).toHaveLength(1);
});

test('an old link is refreshed first, then the same option is downloaded', async ({ page }) => {
  await page.clock.install();
  const { bodies } = await openHome(page, (_body, n) => ({
    json: videoResponse({
      items: [{
        ...videoResponse().items[0],
        formats: videoResponse().items[0].formats.map((f) => ({ ...f, download_url: `${f.download_url}-v${n}` })),
      }],
    }),
  }));
  const asked = await mockDownloads(page);
  await paste(page, `xem ${TT_VIDEO_URL}`);
  await expect(page.locator('.result')).toBeVisible();

  await page.clock.fastForward('56:00'); // links live 60 min; refresh 5 min early
  await page.locator('.more summary').click();
  await page.locator('.formats a').click(); // the 1080p option
  await expect.poll(() => asked).toEqual(['/dl/tok-1080-v2']);
  expect(bodies).toHaveLength(2);
  expect(bodies[1]).toEqual(bodies[0]);
});
