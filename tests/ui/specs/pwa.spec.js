// M14: service worker, offline page, "Share → PasteGo".
const { test, expect } = require('@playwright/test');
const { openHome, cspGuard, mockCdn, mockResolve, videoResponse } = require('./helpers');

test('the service worker installs and serves the offline page without network', async ({ page, context, browserName }) => {
  test.skip(browserName === 'webkit', 'Playwright WebKit has no service workers');
  const checkCsp = await cspGuard(page);
  await page.goto('/');
  await page.evaluate(() => navigator.serviceWorker.ready);
  await expect.poll(() => page.evaluate(() => Boolean(navigator.serviceWorker.controller)), { timeout: 5000 }).toBe(true);

  await context.setOffline(true);
  await page.goto('/khong-co-mang');
  await expect(page.locator('h1')).toHaveText('Bạn đang không có mạng');
  await context.setOffline(false);
  await checkCsp();
});

test('API calls are not answered by the service worker', async ({ page, context, browserName }) => {
  test.skip(browserName === 'webkit', 'Playwright WebKit has no service workers');
  await page.goto('/');
  await page.evaluate(() => navigator.serviceWorker.ready);
  await expect.poll(() => page.evaluate(() => Boolean(navigator.serviceWorker.controller))).toBe(true);
  await context.setOffline(true);
  // Offline, an /api request must fail like any network request (not an
  // offline page, not a cached answer).
  const outcome = await page.evaluate(() =>
    fetch('/api/resolve', { method: 'POST' }).then((r) => `status ${r.status}`, () => 'network error'),
  );
  expect(outcome).toBe('network error');
  await context.setOffline(false);
});

test('opened from Share: the link is filled in, analysed, and the URL cleaned', async ({ page }) => {
  await cspGuard(page);
  await mockCdn(page);
  const bodies = await mockResolve(page, videoResponse());
  const text = encodeURIComponent('xem này https://vt.tiktok.com/ZSa1b2/ hài quá');
  await page.goto(`/share?title=TikTok&text=${text}`);

  await expect(page.locator('.result')).toBeVisible();
  expect(bodies).toEqual([{ url: 'https://vt.tiktok.com/ZSa1b2/' }]);
  expect(new URL(page.url()).pathname).toBe('/');
  expect(new URL(page.url()).search).toBe('');
});

test('shared text without a link: a notice, no request', async ({ page }) => {
  const { bodies } = await openHome(page);
  await page.goto('/share?text=' + encodeURIComponent('chỉ là chữ thôi'));
  await expect(page.locator('.alert-title')).toHaveText(/Không tìm thấy link/);
  await page.waitForTimeout(200);
  expect(bodies).toEqual([]);
});
