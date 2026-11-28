/// <reference lib="dom" />

const { ipcRenderer } = require('electron') as typeof import('electron');

const interactionChannel =
  'shinden-to-anilist:shinden-verification-interaction';

if (
  window.top === window &&
  process.argv.includes(`--shinden-verification-origin=${location.origin}`)
) {
  observeTurnstile();
}

function observeTurnstile() {
  let widget: HTMLElement | null = null;
  const resize = new ResizeObserver(() => {
    if (
      widget === null ||
      widget.getBoundingClientRect().height === 0 ||
      !widget.checkVisibility({
        opacityProperty: true,
        visibilityProperty: true
      })
    ) {
      return;
    }

    ipcRenderer.send(interactionChannel);
    stopWatching();
  });
  const mutations = new MutationObserver(findWidget);
  mutations.observe(document, { childList: true, subtree: true });
  window.addEventListener('pagehide', stopWatching, { once: true });
  findWidget();

  function findWidget() {
    // Shinden renders this child in interaction-only mode. Its separate hint
    // can appear while the check is still running.
    const nextWidget = document.querySelector<HTMLElement>(
      '.lista-turnstile > div'
    );
    if (widget === nextWidget) return;
    resize.disconnect();
    widget = nextWidget;
    if (widget !== null) resize.observe(widget);
  }

  function stopWatching() {
    mutations.disconnect();
    resize.disconnect();
    window.removeEventListener('pagehide', stopWatching);
  }
}
