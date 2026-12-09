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
    // Canonical links point at this test server, and the pages show the
    // project address whatever a local .env says.
    env: {
      BIND_ADDR: `127.0.0.1:${PORT}`,
      PUBLIC_BASE_URL: `http://127.0.0.1:${PORT}`,
      CONTACT_EMAIL: 'contact@pastego.site',
      OPERATOR_NAME: 'PasteGo',
      RUST_LOG: 'warn',
      // Private mode (D30) off: a local .env may set ACCESS_KEY, and then
      // every page would be a bare 404. dotenv never overrides this.
      ACCESS_KEY: '',
    },
    reuseExistingServer: !process.env.CI,
    timeout: 240_000,
  },
});
