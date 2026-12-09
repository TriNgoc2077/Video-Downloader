// M11: paste → resolve → result or error.
const { test, expect } = require('@playwright/test');
const { openHome, paste, apiError, videoResponse, TT_VIDEO_URL } = require('./helpers');

test('a whole message is sent as-is and the link taken is shown', async ({ page }) => {
  const { bodies, checkCsp } = await openHome(page);
  const message = `xem này ${TT_VIDEO_URL}?_r=1 hài quá 😂`;
  await paste(page, message);

  await expect(page.locator('.got-url')).toHaveText('tiktok.com/@meo.cam/video/7658861391901740308');
  await expect(page.locator('.result .title')).toHaveText(/Mèo nhà mình/);
  expect(bodies).toEqual([{ url: message }]);
  await expect(page.locator('#tip')).toBeHidden();
  await checkCsp();
});

test('text without any platform name is refused without a request', async ({ page }) => {
  const { bodies } = await openHome(page);
  await paste(page, 'hôm nay trời đẹp quá');
  await expect(page.locator('.alert-title')).toHaveText(/Không tìm thấy link/);
  await paste(page, '   ');
  await expect(page.locator('.alert-title')).toHaveText(/Hãy dán link/);
  expect(bodies).toEqual([]);
});

test('server errors show the API message and a hint', async ({ page }) => {
  await openHome(page, () =>
    apiError(403, 'PRIVATE_OR_LOGIN_REQUIRED', 'Không tải được bài viết này.'),
  );
  await paste(page, 'https://www.instagram.com/p/abc/');
  await expect(page.locator('.alert-title')).toHaveText('Không tải được bài viết này.');
  await expect(page.locator('.alert-hint')).toHaveText(/công khai/);
  await expect(page.locator('.alert-hint')).not.toHaveText(/ứng dụng Facebook/);
  await expect(page.locator('.alert-action')).toBeHidden();
});

test('a Facebook post that needs a login points to saving in the Facebook app', async ({ page }) => {
  await openHome(page, () =>
    apiError(403, 'PRIVATE_OR_LOGIN_REQUIRED', 'Không tải được bài viết này.'),
  );
  await paste(page, 'xem nè https://www.facebook.com/share/p/1J9TSjjJUA/');
  await expect(page.locator('.alert-title')).toHaveText('Không tải được bài viết này.');
  await expect(page.locator('.alert-hint')).toHaveText(/công khai\. Với bài ảnh Facebook, bạn có thể lưu ảnh ngay trong ứng dụng Facebook\./);
});

test('an X post that needs a login says sensitive posts need one', async ({ page }) => {
  await openHome(page, () =>
    apiError(403, 'PRIVATE_OR_LOGIN_REQUIRED', 'Không tải được bài viết này.'),
  );
  await paste(page, 'https://x.com/someone/status/2130241725197341025?s=09');
  await expect(page.locator('.alert-hint')).toHaveText(/công khai\. Với X, bài bị đánh dấu nội dung nhạy cảm chỉ xem được khi đăng nhập/);
  await expect(page.locator('.alert-hint')).not.toHaveText(/ứng dụng Facebook/);
});

test('429 counts down from Retry-After and blocks the button meanwhile', async ({ page }) => {
  const { bodies } = await openHome(page, () =>
    apiError(429, 'RATE_LIMITED', 'Bạn thao tác quá nhanh, vui lòng thử lại sau ít phút.', { 'Retry-After': '2' }),
  );
  await paste(page, TT_VIDEO_URL);
  await expect(page.locator('.alert-hint')).toHaveText(/sau 2 giây/);
  await expect(page.locator('#go-btn')).toBeDisabled();
  await expect(page.locator('.alert-hint')).toHaveText(/có thể thử lại/, { timeout: 4000 });
  await expect(page.locator('#go-btn')).toBeEnabled();
  expect(bodies).toHaveLength(1);
});

test('offline, then "Thử lại" works', async ({ page }) => {
  await openHome(page, (_body, n) => (n === 1 ? { abort: 'internetdisconnected' } : { json: videoResponse() }));
  await paste(page, TT_VIDEO_URL);
  await expect(page.locator('.alert-title')).toHaveText('Không có kết nối mạng.');
  await page.locator('.alert-action').click();
  await expect(page.locator('.result')).toBeVisible();
});

test('a server failure offers a retry', async ({ page }) => {
  await openHome(page, (_body, n) =>
    n === 1 ? apiError(503, 'UPSTREAM_BLOCKED', 'Nền tảng đang tạm chặn, vui lòng thử lại sau.') : { json: videoResponse() },
  );
  await paste(page, TT_VIDEO_URL);
  await expect(page.locator('.alert-title')).toHaveText(/tạm chặn/);
  await page.locator('.alert-action').click();
  await expect(page.locator('.result')).toBeVisible();
});

test('titles and authors are shown as text, never as HTML', async ({ page }) => {
  const evil = '<img src=x onerror="window.__pwned=1"><script>window.__pwned=1</script>';
  const { checkCsp } = await openHome(page, videoResponse({ title: evil, author: '<b>x</b>' }));
  await paste(page, TT_VIDEO_URL);
  await expect(page.locator('.result .title')).toHaveText(evil);
  await expect(page.locator('.result .author')).toHaveText('<b>x</b>');
  expect(await page.locator('.result img[src="x"], .result script, .result b').count()).toBe(0);
  expect(await page.evaluate(() => window.__pwned)).toBeUndefined();
  await checkCsp();
});

test('pasting into the box starts right away', async ({ page }) => {
  const { bodies } = await openHome(page);
  await page.locator('#link-input').focus();
  await page.evaluate((text) => {
    const input = document.getElementById('link-input');
    const data = new DataTransfer();
    data.setData('text/plain', text);
    input.value = text; // what the browser would insert
    input.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true }));
  }, `coi nè ${TT_VIDEO_URL}`);
  await expect(page.locator('.result')).toBeVisible();
  expect(bodies).toHaveLength(1);
});

test('a YouTube link says it may take a minute, and the note goes with the answer', async ({ page }) => {
  await openHome(page, async () => {
    await new Promise((r) => setTimeout(r, 800));
    return { json: videoResponse() };
  });
  await paste(page, 'https://youtube.com/shorts/iUhKSn4tEgk');
  await expect(page.locator('.status-note')).toHaveText(/YouTube có thể mất tới 1 phút/);
  await expect(page.locator('.result .title')).toBeVisible();
  await expect(page.locator('.status-note')).toHaveCount(0);
});

test('other platforms get no waiting note', async ({ page }) => {
  await openHome(page, async () => {
    await new Promise((r) => setTimeout(r, 500));
    return { json: videoResponse() };
  });
  await paste(page, TT_VIDEO_URL);
  await expect(page.locator('.result .title')).toBeVisible();
  await expect(page.locator('.status-note')).toHaveCount(0);
});

// M32: one tap empties the box for the next link.
test('clear button empties the box and the result', async ({ page }) => {
  await openHome(page);
  const clear = page.locator('#clear-btn');
  await expect(clear).toBeHidden();
  await paste(page, TT_VIDEO_URL);
  await expect(page.locator('.result .title')).toBeVisible();
  await expect(clear).toBeVisible();

  await clear.click();
  await expect(page.locator('#link-input')).toHaveValue('');
  await expect(page.locator('#link-input')).toBeFocused();
  await expect(page.locator('#result')).toBeEmpty();
  await expect(page.locator('#status')).toBeEmpty();
  await expect(page.locator('#tip')).toBeVisible();
  await expect(clear).toBeHidden();

  await page.locator('#link-input').fill('x');
  await expect(clear).toBeVisible();
});

test('clear button cancels an analysis in progress', async ({ page }) => {
  await openHome(page, async () => {
    await new Promise((r) => setTimeout(r, 1500));
    return { json: videoResponse() };
  });
  await paste(page, TT_VIDEO_URL);
  await expect(page.locator('#go-btn')).toHaveClass(/is-busy/);
  await page.locator('#clear-btn').click();
  await expect(page.locator('#go-btn')).not.toHaveClass(/is-busy/);
  await expect(page.locator('#go-btn .btn-label')).toHaveText('Lấy video');
  await expect(page.locator('.skel')).toHaveCount(0);
  await page.waitForTimeout(1800);
  await expect(page.locator('#result')).toBeEmpty();
});

test('clear button keeps the 429 countdown', async ({ page }) => {
  await openHome(page, () =>
    apiError(429, 'RATE_LIMITED', 'Bạn thao tác quá nhanh, vui lòng thử lại sau ít phút.', { 'Retry-After': '3' }),
  );
  await paste(page, TT_VIDEO_URL);
  await expect(page.locator('#go-btn')).toBeDisabled();
  await page.locator('#clear-btn').click();
  await expect(page.locator('#go-btn')).toBeDisabled();
  await expect(page.locator('#go-btn')).toBeEnabled({ timeout: 5000 });
});
