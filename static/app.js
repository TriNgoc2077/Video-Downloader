'use strict';
// PasteGo UI. M10: page skeleton only (the paste box grows with its text).
// The resolve flow (fetch /api/resolve, results, errors) arrives in M11.

(() => {
  const input = document.getElementById('link-input');
  if (!input) return;

  // CSSOM writes (el.style.x = …) are allowed by our CSP; style="" attributes are not.
  const grow = () => {
    input.style.height = 'auto';
    input.style.height = `${input.scrollHeight + 2}px`;
  };
  input.addEventListener('input', grow);
})();
