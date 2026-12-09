// M34: EN | VI switch (D35). Same address, the cookie picks the language.
const { test, expect } = require('@playwright/test');
const { openHome, paste, cspGuard, mockCdn, mockResolve, videoResponse } = require('./helpers');

test('EN switches the page to English and stays on it; VI comes back', async ({ page }) => {
  const checkCsp = await cspGuard(page);
  await mockCdn(page);
  await mockResolve(page, videoResponse());
  await page.goto('/tai-video-tiktok');
  await expect(page.locator('html')).toHaveAttribute('lang', 'vi');

  await page.locator('.lang-switch a[hreflang="en"]').click();
  await expect(page).toHaveURL(/\/tai-video-tiktok$/);
  await expect(page.locator('html')).toHaveAttribute('lang', 'en');
  await expect(page.locator('#go-btn')).toHaveText('Get video');
  await expect(page.locator('.lang-switch a[hreflang="en"]')).toHaveAttribute('aria-current', 'true');

  // Script texts and server texts follow too.
  await paste(page, 'nice weather today');
  await expect(page.locator('.alert-title')).toHaveText(/No Instagram, Facebook, TikTok, YouTube or X link/);
  await paste(page, 'https://www.tiktok.com/@meo.cam/video/7658861391901740308');
  await expect(page.locator('.got-label')).toHaveText('Link found:');
  await expect(page.locator('.result .actions')).toContainText('Download video 540p');

  // Other pages remember the choice.
  await page.goto('/cau-hoi-thuong-gap');
  await expect(page.locator('html')).toHaveAttribute('lang', 'en');

  await page.locator('.lang-switch a[hreflang="vi"]').click();
  await expect(page).toHaveURL(/\/cau-hoi-thuong-gap$/);
  await expect(page.locator('html')).toHaveAttribute('lang', 'vi');
  await checkCsp();
});

test.describe('a browser set to English', () => {
  test.use({ locale: 'en-US' });

  test('gets English without choosing', async ({ page }) => {
    await openHome(page);
    await expect(page.locator('html')).toHaveAttribute('lang', 'en');
    await expect(page.locator('#paste-btn')).toContainText('Paste');
    await expect(page.locator('#clear-btn')).toHaveAttribute('aria-label', 'Clear');
  });
});

test('English sizes use a decimal point', async ({ page, context }) => {
  await context.addCookies([{ name: 'pg_lang', value: 'en', url: 'http://127.0.0.1:8092' }]);
  await openHome(page);
  await paste(page, 'https://www.tiktok.com/@meo.cam/video/7658861391901740308');
  await expect(page.locator('.result')).toContainText('6.1 MB');
});
