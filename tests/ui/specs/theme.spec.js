// Light / dark switch in the header (static/theme.js, inlined in <head>).
const { test, expect } = require('@playwright/test');
const { cspGuard } = require('./helpers');

const bg = (page) => page.evaluate(() => getComputedStyle(document.body).backgroundColor);
const themeAttr = (page) => page.evaluate(() => document.documentElement.getAttribute('data-theme'));
const saved = (page) => page.evaluate(() => localStorage.getItem('pg-theme'));
const barColor = (page) =>
  page.evaluate(() => [...document.querySelectorAll('meta[name="theme-color"]')].map((m) => m.content));

const LIGHT_BG = 'rgb(245, 244, 254)';
const DARK_BG = 'rgb(17, 14, 38)';

test.describe('phone set to dark', () => {
  test.use({ colorScheme: 'dark' });

  test('follows the phone, switches to light, remembers it across pages', async ({ page }) => {
    const checkCsp = await cspGuard(page);
    await page.goto('/');
    const button = page.getByRole('button', { name: 'Giao diện tối' });
    await expect(button).toHaveAttribute('aria-pressed', 'true');
    expect(await bg(page)).toBe(DARK_BG);
    expect(await themeAttr(page)).toBeNull();
    await expect(page.locator('.theme-toggle .icon-sun')).toBeVisible();

    await button.click();
    await expect(button).toHaveAttribute('aria-pressed', 'false');
    expect(await bg(page)).toBe(LIGHT_BG);
    expect(await saved(page)).toBe('light');
    expect(await barColor(page)).toEqual(['#f5f4fe', '#f5f4fe']);
    await expect(page.locator('.theme-toggle .icon-moon')).toBeVisible();

    // The choice is applied before paint on the next page (no script needed later).
    await page.goto('/huong-dan-cai-dat');
    expect(await themeAttr(page)).toBe('light');
    expect(await bg(page)).toBe(LIGHT_BG);
    await checkCsp();
  });

  test('picking the phone\'s theme again forgets the choice', async ({ page }) => {
    await page.goto('/');
    const button = page.locator('.theme-toggle');
    await button.click(); // light (saved)
    await button.click(); // dark = the phone's theme → follow the phone again
    expect(await saved(page)).toBeNull();
    expect(await themeAttr(page)).toBeNull();
    expect(await bg(page)).toBe(DARK_BG);
    expect(await barColor(page)).toEqual(['#f5f4fe', '#110e26']);
  });
});

test.describe('phone set to light', () => {
  test.use({ colorScheme: 'light' });

  test('a saved dark choice wins over the phone', async ({ page }) => {
    await page.addInitScript(() => localStorage.setItem('pg-theme', 'dark'));
    await page.goto('/');
    expect(await themeAttr(page)).toBe('dark');
    expect(await bg(page)).toBe(DARK_BG);
    await expect(page.locator('.theme-toggle')).toHaveAttribute('aria-pressed', 'true');
  });

  test('the error page has the switch too', async ({ page }) => {
    await page.goto('/khong-co');
    await page.locator('.theme-toggle').click();
    expect(await bg(page)).toBe(DARK_BG);
  });
});
