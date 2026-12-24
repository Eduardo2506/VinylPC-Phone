(function () {
  if (window.top !== window || location.origin !== 'https://music.youtube.com' || window.__vinyl) return;
  window.__vinyl = true;
  var tries = 0;

  function read(key) {
    var value = window.ytcfg && window.ytcfg.get ? window.ytcfg.get(key) : null;
    return value === undefined || value === null ? null : String(value);
  }

  function look() {
    tries += 1;
    if (read('LOGGED_IN') === 'true') {
      window.ipc.postMessage(JSON.stringify({
        kind: 'signed-in',
        visitor: read('VISITOR_DATA'),
        sync: read('DATASYNC_ID'),
        page: read('DELEGATED_SESSION_ID'),
        index: read('SESSION_INDEX')
      }));
    } else if (tries < 240) {
      setTimeout(look, 250);
    }
  }

  look();
})();
