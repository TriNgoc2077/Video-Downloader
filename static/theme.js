// Light / dark theme. Inlined into <head> (the CSP allows it by hash) so a
// saved choice applies before the first paint: no flash of the wrong theme.
// No saved choice = follow the phone's setting. Choosing the same theme as
// the phone forgets the choice, so the page follows the phone again.
(function () {
  var KEY = 'pg-theme';
  var COLORS = { light: '#f5f4fe', dark: '#110e26' };
  var root = document.documentElement;
  var system = window.matchMedia('(prefers-color-scheme: dark)');
  var memory = null; // used when storage is blocked (this page only)

  function saved() {
    try {
      var t = localStorage.getItem(KEY);
      return t === 'light' || t === 'dark' ? t : null;
    } catch (e) {
      return memory;
    }
  }

  function systemTheme() {
    return system.matches ? 'dark' : 'light';
  }

  function apply() {
    var choice = saved();
    var theme = choice || systemTheme();
    if (choice) root.setAttribute('data-theme', choice);
    else root.removeAttribute('data-theme');
    // Browser bar colour (Android, installed app).
    var metas = document.querySelectorAll('meta[name="theme-color"]');
    for (var i = 0; i < metas.length; i++) {
      var own = metas[i].media.indexOf('dark') >= 0 ? 'dark' : 'light';
      metas[i].content = COLORS[choice || own];
    }
    var buttons = document.querySelectorAll('.theme-toggle');
    for (var j = 0; j < buttons.length; j++) {
      buttons[j].setAttribute('aria-pressed', String(theme === 'dark'));
    }
  }

  function toggle() {
    var next = (saved() || systemTheme()) === 'dark' ? 'light' : 'dark';
    memory = next === systemTheme() ? null : next;
    try {
      if (memory) localStorage.setItem(KEY, memory);
      else localStorage.removeItem(KEY);
    } catch (e) {
      // Storage blocked: `memory` keeps the choice for this page.
    }
    apply();
  }

  apply();
  document.addEventListener('DOMContentLoaded', apply);
  document.addEventListener('click', function (event) {
    if (event.target.closest && event.target.closest('.theme-toggle')) toggle();
  });
  system.addEventListener('change', apply);
  // Another tab changed the theme.
  window.addEventListener('storage', function (event) {
    if (event.key === KEY) apply();
  });
})();
