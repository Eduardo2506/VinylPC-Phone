(function () {
  if (window.top !== window || location.origin !== 'https://open.spotify.com' || window.__vinyl) return;
  window.__vinyl = true;
  var wanted = ['authorization', 'client-token', 'app-platform', 'spotify-app-version'];
  var names = 'libraryV\\d+|fetchLibraryTracks|fetchPlaylistContents|fetchPlaylistWithGatedEntityRelations|fetchPlaylist|profileAttributes';
  var likedNames = ['fetchLibraryTracks'];
  var playlistNames = ['fetchPlaylistContents', 'fetchPlaylist', 'fetchPlaylistWithGatedEntityRelations'];
  var session = {};
  var queries = {};
  var scanned = {};
  var reading = false;
  var askAfter = 0;
  var plainFetch = window.fetch;

  function tell(message) {
    window.ipc.postMessage(JSON.stringify(message));
  }

  function wait(ms) {
    return new Promise(function (done) { setTimeout(done, ms); });
  }

  function keepHeaders(url, headers) {
    if (!headers || !/^https:\/\/[a-z0-9.-]+\.spotify\.com\//.test(url)) return;
    new Headers(headers).forEach(function (value, name) {
      if (wanted.indexOf(name) >= 0 && value) session[name] = value;
    });
  }

  function keepQuery(url, body) {
    if (url.indexOf('/pathfinder/') < 0) return;
    var address = new URL(url, location.href);
    var post = typeof body === 'string' && body.charAt(0) === '{';
    var said = post ? JSON.parse(body) : {
      operationName: address.searchParams.get('operationName'),
      variables: JSON.parse(address.searchParams.get('variables') || '{}'),
      extensions: JSON.parse(address.searchParams.get('extensions') || '{}')
    };
    var hash = said.extensions && said.extensions.persistedQuery && said.extensions.persistedQuery.sha256Hash;
    if (!said.operationName || !hash) return;
    address.search = '';
    queries[said.operationName] = { name: said.operationName, hash: hash, variables: said.variables || {}, url: address.toString(), post: post };
  }

  window.fetch = function (input, init) {
    try {
      var url = typeof input === 'string' ? input : (input && (input.url || input.href)) || '';
      if (input && input.headers) keepHeaders(url, input.headers);
      if (init && init.headers) keepHeaders(url, init.headers);
      if (init && typeof init.body === 'string') keepQuery(url, init.body);
      else if (url.indexOf('/pathfinder/') >= 0 && input && input.clone) input.clone().text().then(function (body) { keepQuery(url, body); }).catch(function () {});
      else keepQuery(url, null);
    } catch (e) {}
    return plainFetch.apply(this, arguments);
  };

  function findQueries() {
    var scripts = [].map.call(document.scripts, function (s) { return s.src; });
    performance.getEntriesByType('resource').forEach(function (e) { scripts.push(e.name); });
    scripts = scripts.filter(function (src, i) { return /spotifycdn\.com\/.*\.js(?:[?#]|$)/.test(src) && !scanned[src] && scripts.indexOf(src) === i; });
    return Promise.all(scripts.map(function (src) {
      scanned[src] = true;
      return plainFetch(src).then(function (r) { return r.text(); }).then(function (code) {
        [
          new RegExp('["\'](' + names + ')["\']\\s*,\\s*["\']query["\']\\s*,\\s*["\']([0-9a-f]{64})["\']', 'g'),
          new RegExp('(?:operationName|name)\\s*:\\s*["\'](' + names + ')["\'][^}]{0,220}?(?:sha256Hash|hash)\\s*:\\s*["\']([0-9a-f]{64})["\']', 'g')
        ].forEach(function (shape) {
          var m;
          while ((m = shape.exec(code))) {
            if (!queries[m[1]]) queries[m[1]] = { name: m[1], hash: m[2], variables: null, url: 'https://api-partner.spotify.com/pathfinder/v2/query', post: true };
          }
        });
      }).catch(function () {});
    }));
  }

  function usual(name) {
    if (/^libraryV/.test(name)) {
      return {
        filters: [], order: null, textFilter: '',
        features: ['LIKED_SONGS', 'YOUR_EPISODES_V2', 'PRERELEASES', 'PRERELEASES_V2', 'CLIPS', 'EVENTS'],
        limit: 50, offset: 0, flatten: true, expandedFolders: [], folderUri: null, includeFoldersWhenFlattening: true
      };
    }
    if (name === 'profileAttributes') return {};
    if (name === 'fetchPlaylistContents') return { offset: 0, limit: 100 };
    if (/^fetchPlaylist/.test(name)) return { offset: 0, limit: 100, enableWatchFeedEntrypoint: false };
    return { offset: 0, limit: 50 };
  }

  function known(order) {
    return order.filter(function (name) { return queries[name]; }).map(function (name) { return queries[name]; });
  }

  function newestLibrary() {
    var found = Object.keys(queries).filter(function (name) { return /^libraryV\d+$/.test(name); });
    found.sort(function (a, b) { return parseInt(b.slice(8), 10) - parseInt(a.slice(8), 10); });
    return queries[found[0]];
  }

  function ask(query, change) {
    var variables = Object.assign(usual(query.name), query.variables || {}, change);
    var extensions = { persistedQuery: { version: 1, sha256Hash: query.hash } };
    function go(attempt) {
      var headers = Object.assign({ accept: 'application/json' }, session);
      var sent;
      if (query.post) {
        headers['content-type'] = 'application/json;charset=UTF-8';
        sent = plainFetch(query.url, { method: 'POST', headers: headers, body: JSON.stringify({ variables: variables, operationName: query.name, extensions: extensions }) });
      } else {
        sent = plainFetch(query.url + '?operationName=' + encodeURIComponent(query.name) + '&variables=' + encodeURIComponent(JSON.stringify(variables)) + '&extensions=' + encodeURIComponent(JSON.stringify(extensions)), { headers: headers });
      }
      return sent.then(function (r) {
        if ([429, 502, 503].indexOf(r.status) >= 0 && attempt < 5) {
          var pause = Math.min(30, Math.max(1, parseInt(r.headers.get('retry-after'), 10) || Math.pow(2, attempt)));
          return wait(pause * 1000).then(function () { return go(attempt + 1); });
        }
        if (!r.ok) throw new Error(String(r.status));
        return r.json();
      }).then(function (page) {
        if (!page || !page.data) throw new Error('empty');
        return page;
      });
    }
    return go(0);
  }

  function follow(value, path) {
    return path.reduce(function (at, key) { return at && at[key]; }, value);
  }

  function listIn(page, paths) {
    for (var i = 0; i < paths.length; i++) {
      var list = follow(page, paths[i]);
      if (list && Array.isArray(list.items)) return list;
    }
    return null;
  }

  function gather(value, uri, out) {
    if (Array.isArray(value)) {
      value.forEach(function (v) { gather(v, null, out); });
    } else if (value && typeof value === 'object') {
      var here = typeof value.uri === 'string' ? value.uri : uri;
      var id = here && /^spotify:(?:user:[^:]+:)?playlist:([A-Za-z0-9]+)$/.exec(here);
      if (id && typeof value.name === 'string') {
        if (!out.some(function (p) { return p.id === id[1]; })) out.push({ id: id[1], name: value.name });
        return;
      }
      Object.keys(value).forEach(function (key) { gather(value[key], key === 'data' ? value._uri : null, out); });
    }
  }

  function readAll(query, change, paths, size, onPage) {
    function next(offset, before) {
      return ask(query, Object.assign({ offset: offset, limit: size }, change)).then(function (page) {
        var list = listIn(page, paths);
        if (!list) throw new Error('shape');
        var now = JSON.stringify(list.items);
        if (!list.items.length || now === before) return offset;
        onPage(list.items, page);
        var reached = offset + list.items.length;
        if (typeof list.totalCount === 'number' && reached >= list.totalCount) return reached;
        return next(reached, now);
      });
    }
    return next(0, null);
  }

  function readTracks(options, change, paths, size) {
    var items = [];
    var query = options[0];
    if (!query) return Promise.reject(new Error('missing'));
    return readAll(query, change, paths, size, function (page) { items = items.concat(page); }).then(function () { return items; }).catch(function (e) {
      if (options.length < 2) throw e;
      return readTracks(options.slice(1), change, paths, size);
    });
  }

  function readProfile() {
    var query = queries.profileAttributes;
    if (!query) return Promise.resolve();
    return ask(query, {}).then(function (page) {
      var profile = follow(page, ['data', 'me', 'profile']) || {};
      var photos = (follow(profile, ['avatar', 'sources']) || []).slice();
      photos.sort(function (a, b) { return (b.width || 0) - (a.width || 0); });
      tell({ kind: 'account', name: profile.name || '', photo: (photos[0] && photos[0].url) || '' });
    }).catch(function () {});
  }

  function readLibrary(library) {
    var lists = [];
    var lost = 0;
    var key = library.name;
    return readAll(library, { filters: [], textFilter: '', flatten: true, expandedFolders: [], folderUri: null }, [['data', 'me', key], ['data', 'me', 'libraryV3']], 50, function (items) {
      gather(items, null, lists);
    }).then(function () {
      var jobs = [{ name: '', liked: true }].concat(lists);
      function step(i) {
        if (i >= jobs.length) return;
        var job = jobs[i];
        tell({ kind: 'progress', done: i, total: jobs.length, name: job.name });
        var read = job.liked
          ? readTracks(known(likedNames), {}, [['data', 'me', 'library', 'tracks'], ['data', 'me', 'libraryV3', 'tracks'], ['data', 'me', 'tracks']], 50)
          : readTracks(known(playlistNames), { uri: 'spotify:playlist:' + job.id }, [['data', 'playlistV2', 'content'], ['data', 'playlist', 'content']], 100);
        return read.then(function (items) {
          tell({ kind: 'list', name: job.name, liked: !!job.liked, items: items });
        }).catch(function (e) {
          lost++;
          tell({ kind: 'lost', name: job.name, liked: !!job.liked, why: String(e && e.message) });
        }).then(function () { return wait(150); }).then(function () { return step(i + 1); });
      }
      return step(0);
    }).then(function () { tell({ kind: 'done', lost: lost }); });
  }

  function tick() {
    if (reading) return;
    findQueries().then(function () {
      var library = newestLibrary();
      var ready = library && known(likedNames)[0] && known(playlistNames)[0];
      if (reading || !ready || !session.authorization || !session['client-token'] || Date.now() < askAfter) return;
      askAfter = Date.now() + 5000;
      return ask(library, { offset: 0, limit: 50 }).then(function (page) {
        if (reading || !follow(page, ['data', 'me', library.name])) return;
        reading = true;
        tell({ kind: 'signed-in' });
        return readProfile().then(function () { return readLibrary(library); }).catch(function (e) { tell({ kind: 'failed', why: String(e && e.message) }); });
      });
    }).catch(function () {});
  }

  setInterval(tick, 1500);
})();
