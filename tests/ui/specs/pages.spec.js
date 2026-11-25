// Every page the sitemap lists (Phase 3): opens without CSP violations, in
// light and dark, and every internal link on it leads somewhere real.
const { test, expect } = require('@playwright/test');
const { cspGuard } = require('./helpers');

/** Paths from /sitemap.xml: the same list the site, footer and tests use. */
async function sitemapPaths(request) {
  const xml = await (await request.get('/sitemap.xml')).text();
  const paths = [...xml.matchAll(/<loc>([^<]+)<\/loc>/g)].map((m) => new URL(m[1]).pathname);
  expect(paths.length).toBeGreaterThan(1);
  return paths;
}

for (const scheme of ['light', 'dark']) {
  test.describe(`${scheme} theme`, () => {
    test.use({ colorScheme: scheme });

    test('every sitemap page opens cleanly, with footer and theme switch', async ({ page, request }) => {
      const checkCsp = await cspGuard(page);
      for (const path of await sitemapPaths(request)) {
        const response = await page.goto(path);
        expect(response.status(), path).toBe(200);
        await expect(page.locator('h1'), path).toHaveCount(1);
        await expect(page.locator('.theme-toggle'), path).toBeVisible();
        await expect(page.locator('footer .foot-note'), path).toContainText('không liên kết với Meta');
        if (path !== '/') {
          await expect(page.locator('.crumbs a[href="/"]'), path).toBeVisible();
        }
      }
      await checkCsp();
    });
  });
}

test('every internal link on every page answers 200, and every #anchor exists', async ({ page, request }) => {
  const seen = new Set();
  for (const path of await sitemapPaths(request)) {
    await page.goto(path);
    const hrefs = await page.locator('a[href^="/"], a[href^="#"]').evaluateAll((links) =>
      links.map((a) => a.getAttribute('href')),
    );
    for (const href of hrefs) {
      const url = new URL(href, page.url());
      if (url.hash) {
        // The target must exist on its own page.
        const target = url.pathname === new URL(page.url()).pathname
          ? page
          : await (async () => { const p = await page.context().newPage(); await p.goto(url.pathname); return p; })();
        await expect(target.locator(`[id="${decodeURIComponent(url.hash.slice(1))}"]`), `${path} → ${href}`).toHaveCount(1);
        if (target !== page) await target.close();
      }
      if (seen.has(url.pathname)) continue;
      seen.add(url.pathname);
      const response = await request.get(url.pathname);
      expect(response.status(), `${path} → ${href}`).toBe(200);
    }
  }
});
