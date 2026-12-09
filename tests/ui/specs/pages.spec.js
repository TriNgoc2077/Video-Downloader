// Every page the sitemap lists (Phase 3): opens without CSP violations, in
// light and dark, and every internal link on it leads somewhere real.
const { test, expect } = require('@playwright/test');
const { cspGuard, openHome, paste, apiError, mockCdn, mockResolve, videoResponse, TT_VIDEO_URL } = require('./helpers');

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

test('a post on the takedown list says so, without a retry button', async ({ page }) => {
  const { checkCsp } = await openHome(page, () =>
    apiError(451, 'CONTENT_REMOVED', 'Bài này đã được gỡ khỏi PasteGo theo yêu cầu của chủ sở hữu.'),
  );
  await paste(page, TT_VIDEO_URL);
  const alert = page.locator('#status .alert');
  await expect(alert.locator('.alert-title')).toHaveText('Bài này đã được gỡ khỏi PasteGo theo yêu cầu của chủ sở hữu.');
  await expect(alert.locator('.alert-hint')).toContainText('Chủ sở hữu bản quyền đã yêu cầu gỡ bài này');
  await expect(alert.locator('.alert-action')).toBeHidden();
  await checkCsp();
});

test('a YouTube video over 3 minutes says only short videos work, without a retry button', async ({ page }) => {
  const { checkCsp } = await openHome(page, () => apiError(422, 'TOO_LONG', 'Video quá dài để tải.'));
  await paste(page, 'https://youtu.be/dQw4w9WgXcQ');
  const alert = page.locator('#status .alert');
  await expect(alert.locator('.alert-title')).toHaveText('Video quá dài để tải.');
  await expect(alert.locator('.alert-hint')).toContainText('tối đa 3 phút');
  await expect(alert.locator('.alert-action')).toBeHidden();
  await checkCsp();
});

for (const path of ['/tai-video-tiktok', '/tai-video-instagram', '/tai-video-facebook']) {
  test(`the paste tool works on ${path}, for any platform`, async ({ page }) => {
    const checkCsp = await cspGuard(page);
    await mockCdn(page);
    const bodies = await mockResolve(page, videoResponse());
    await page.goto(path);
    // The tool is on the first screen.
    await expect(page.locator('#link-input')).toBeInViewport();
    // A TikTok link on the Instagram page works too: one tool for all.
    await paste(page, `xem nè ${TT_VIDEO_URL}`);
    await expect(page.locator('.result .title')).toHaveText(videoResponse().title);
    expect(bodies[0].url).toContain(TT_VIDEO_URL);
    await expect(page.locator('.crumbs [aria-current="page"]')).toBeVisible();
    await checkCsp();
  });
}

test('an error links to its FAQ answer, which opens by itself', async ({ page }) => {
  const { checkCsp } = await openHome(page, () =>
    apiError(403, 'PRIVATE_OR_LOGIN_REQUIRED', 'Không tải được bài viết này.'),
  );
  await paste(page, TT_VIDEO_URL);
  const more = page.locator('#status .alert-more a');
  await expect(more).toHaveText('Xem thêm');
  await expect(more).toHaveAttribute('href', '/cau-hoi-thuong-gap#bai-rieng-tu');
  await more.click();
  await expect(page).toHaveURL(/\/cau-hoi-thuong-gap#bai-rieng-tu$/);
  await expect(page.locator('#bai-rieng-tu')).toHaveAttribute('open', '');
  await expect(page.locator('#bai-rieng-tu p').first()).toBeVisible();
  // Other answers stay closed.
  await expect(page.locator('#link-het-han')).not.toHaveAttribute('open', '');
  await checkCsp();
});
