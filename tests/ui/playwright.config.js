// @ts-check
// Browser tests for the PasteGo pages. The real server renders the pages
// (templates, CSP, assets); /api/resolve, /dl and thumbnails are mocked in
// each test, so nothing reaches Instagram / Facebook / TikTok.
//
//   npm test                       all projects
//   npx playwright test --project=android
//
// The `iphone` project needs WebKit's system libraries once:
//   sudo npx playwright install-deps webkit
const { defineConfig, devices } = require('@playwright/test');

const PORT = 8092;

module.exports = defineConfig({
  testDir: './specs',
  timeout: 20_000,
  fullyParallel: true,
  reporter: [['list']],
  use: {
    baseURL: `http://127.0.0.1:${PORT}`,
    locale: 'vi-VN',
    trace: 'retain-on-failure',
  },
  projects: [
    { name: 'android', use: { ...devices['Galaxy S24'] } },
    // WebKit: once a service worker controls the page, page.route() no longer
    // sees its requests, even those the worker passes through (/api, /dl).
    // The mocks need it, so the worker is blocked here; pwa.spec.js turns it
    // back on for its own tests.
    { name: 'iphone', use: { ...devices['iPhone 15'], serviceWorkers: 'block' } },
    { name: 'desktop', use: { ...devices['Desktop Chrome'] } },
  ],
  webServer: {
    command: 'cargo run --quiet --manifest-path ../../Cargo.toml',
    url: `http://127.0.0.1:${PORT}/healthz`,
    env: { BIND_ADDR: `127.0.0.1:${PORT}`, RUST_LOG: 'warn' },
    reuseExistingServer: !process.env.CI,
    timeout: 240_000,
  },
});
