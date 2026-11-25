'use strict';
// /huong-dan-cai-dat: open the guide for this device, offer Chrome's
// install prompt when there is one, and say so when already installed.
(() => {
  const $ = (id) => document.getElementById(id);
  const android = $('android');
  const iphone = $('iphone');
  if (!android || !iphone) return;

  const ua = navigator.userAgent;
  // iPadOS reports itself as a Mac; touch tells them apart.
  const isIos = /iPhone|iPad|iPod/.test(ua) || (/Macintosh/.test(ua) && navigator.maxTouchPoints > 1);
  if (isIos) {
    iphone.open = true;
    android.open = false;
    iphone.parentNode.insertBefore(iphone, android); // the right guide first
  }

  const installed = () => {
    $('installed-note').hidden = false;
    $('install-btn').hidden = true;
  };
  if (matchMedia('(display-mode: standalone)').matches || navigator.standalone) installed();

  // Chrome (Android, desktop) fires this when the site can be installed.
  let prompt = null;
  window.addEventListener('beforeinstallprompt', (event) => {
    event.preventDefault();
    prompt = event;
    $('install-btn').hidden = false;
  });
  $('install-btn').addEventListener('click', async () => {
    if (!prompt) return;
    prompt.prompt();
    await prompt.userChoice;
    prompt = null;
    $('install-btn').hidden = true;
  });
  window.addEventListener('appinstalled', installed);
})();
