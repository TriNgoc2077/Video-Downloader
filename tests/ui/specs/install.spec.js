// M15: install guide opens the right section for the device.
const { test, expect } = require('@playwright/test');
const { cspGuard } = require('./helpers');

test('Android (and others) see the Android guide open', async ({ page, browserName }) => {
  test.skip(browserName === 'webkit', 'the iphone project has its own case');
  const checkCsp = await cspGuard(page);
  await page.goto('/huong-dan-cai-dat');
  await expect(page.locator('#android')).toHaveAttribute('open', '');
  await expect(page.locator('#iphone')).not.toHaveAttribute('open', '');
  await checkCsp();
});

test.describe('on an iPhone', () => {
  test.use({
    userAgent:
      'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1',
  });
  test('the iPhone guide is open and first', async ({ page }) => {
    await page.goto('/huong-dan-cai-dat');
    await expect(page.locator('#iphone')).toHaveAttribute('open', '');
    await expect(page.locator('#android')).not.toHaveAttribute('open', '');
    const first = await page.locator('details.platform').first().getAttribute('id');
    expect(first).toBe('iphone');
  });
});

test('the paste button is there where the clipboard can be read', async ({ page }) => {
  await page.goto('/');
  const canRead = await page.evaluate(() => typeof navigator.clipboard?.readText === 'function');
  await expect(page.locator('#paste-btn')).toBeVisible({ visible: canRead });
});
