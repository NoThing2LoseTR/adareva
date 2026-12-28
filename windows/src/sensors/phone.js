(function () {
  var root = document.documentElement, ask = window.fetch, answered = Date.now(), lock = null, asking = false, film = null;
  var version = 'ADAREVA_VERSION', came = Date.now(), loading = false, stuck = false, frame = false, missed = 0;
  var night = document.createElement('div');
  night.id = 'gece';
  night.style.cssText = 'position:fixed;top:0;right:0;bottom:0;left:0;background:#000;z-index:2147483647;display:none';
  document.body.appendChild(night);
  var agent = navigator.userAgent, android = /Android/.test(agent), apple = /iP(hone|ad|od)/.test(agent) || (/Mac/.test(agent) && 'ontouchend' in document);
  var go = root.requestFullscreen || root.webkitRequestFullscreen, touch = 'ontouchstart' in window || navigator.maxTouchPoints > 0;
  var alone = navigator.standalone === true || (window.matchMedia && matchMedia('(display-mode: fullscreen), (display-mode: standalone)').matches);
  var tr = root.lang === 'tr', tapped = false, hint = null;
  function say(words, button) {
    if (hint) hint.parentNode.removeChild(hint);
    hint = null;
    if (!words) return;
    hint = document.createElement('div');
    hint.id = 'ipucu';
    hint.style.cssText = 'position:fixed;left:50%;bottom:12px;bottom:calc(env(safe-area-inset-bottom,0px) + 12px);-webkit-transform:translateX(-50%);transform:translateX(-50%);box-sizing:border-box;max-width:92%;padding:9px 16px;border-radius:18px;background:#1b2166;border:1px solid #5560e0;color:#fff;font:600 14px/1.35 Inter,Saira,sans-serif;text-align:center;z-index:2147483000';
    hint.appendChild(document.createTextNode(words));
    if (button) {
      var b = document.createElement('button');
      b.type = 'button';
      b.textContent = tr ? 'Tamam' : 'OK';
      b.style.cssText = 'margin-left:10px;padding:4px 14px;border:0;border-radius:12px;background:#5560e0;color:#fff;font:inherit';
      b.addEventListener('click', function () { try { localStorage.setItem('adareva-ipucu', '1'); } catch (e) {} say(''); });
      hint.appendChild(b);
    }
    document.body.appendChild(hint);
  }
  function told() { try { return localStorage.getItem('adareva-ipucu') === '1'; } catch (e) { return false; } }
  function full() { return !!(document.fullscreenElement || document.webkitFullscreenElement); }
  if (touch) setTimeout(function () {
    if (tapped || full()) return;
    if (apple) say(tr ? 'Ekran kapanmasın diye bir kez dokunun' : 'Tap once to keep the screen on');
    else if (go && !alone) {
      say(tr ? 'Bir kez dokunun: panel bütün ekranı kaplasın' : 'Tap once: the panel fills the whole screen');
      setTimeout(function () { if (!tapped) say(''); }, 20000);
    }
  }, 4000);
  addEventListener('click', function (e) {
    if (!tapped) {
      tapped = true;
      say('');
      if (apple && !go && !alone && !told()) setTimeout(function () {
        if (/Version\/[\d.]+/.test(agent)) say(tr ? 'Tarayıcının çubuğu da kalksın isterseniz: Paylaş → Ana Ekrana Ekle, sonra paneli oradan açın.' : 'To be rid of the browser\u2019s bar too: Share → Add to Home Screen, then open the panel from there.', true);
        else say(tr ? 'Tarayıcının çubuğu da kalksın isterseniz: bu adresi Safari\u2019de açıp Paylaş → Ana Ekrana Ekle deyin, sonra paneli oradan açın.' : 'To be rid of the browser\u2019s bar too: open this address in Safari, there Share → Add to Home Screen, then open the panel from there.', true);
      }, 1200);
    }
    if (go && !document.fullscreenElement && !document.webkitFullscreenElement) { try { var p = go.call(root); if (p && p.catch) p.catch(function () {}); } catch (e) {} }
    hold();
    if (film && apple && film.muted) { film.muted = film.loop = false; start(); }
  }, true);
  var plain = 'data:video/webm;base64,GkXfo59ChoEBQveBAULygQRC84EIQoKEd2VibUKHgQJChYECGFOAZwEAAAAAAATbEU2bdLpNu4tTq4QVSalmU6yBoU27i1OrhBZUrmtTrIHGTbuMU6uEElTDZ1OsggEMTbuMU6uEHFO7a1OsggTF7AEAAAAAAABZAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAVSalmoCrXsYMPQkBNgIRMYXZmV0GETGF2ZkSJiEDTiAAAAAAAFlSua8GuAQAAAAAAADjXgQFzxYgAAAAAAAAAAZyBACK1nIN1bmSIgQCGhVZfVlA4g4EBI+ODhDuaygDgibCBoLqBWpqBAhJUw2fQc3PNY8CLY8WIAAAAAAAAAAFnyJhFo4dFTkNPREVSRIeLTGF2YyBsaWJ2cHhnyKFFo4hEVVJBVElPTkSHkzAwOjAwOjIwLjAwMDAwMDAwMAAfQ7Z1QQnngQCjvIEAAIBQBQCdASqgAFoAC8cIhYWImYSIP4IABigPCHVUmu4h1VJruIdVSa7iHVUmu4h1VJruIbwA/ua1AKOmgQPoAHEDAC8RyAAYABi39AwAABWACsAFYAKwAVgArABV4P7p3QCjpoEH0ABxAwAvEZwAGAAYt/QMAAAVgArABWACsAFYAKwAVeD+7GcAo6aBC7gAcQMALxFwABgAGLf0DAAAFYAKwAVgArABWACsAFXg/u48AKOmgQ+gAHEDAC8RSAAYABi39AwAABWACsAFYAKwAVgArABV4P7vJECjpoETiABxAwAvERwAGAAYt/QMAAAVgArABWACsAFYAKwAVeD+8BggH0O2dUD054IXcKOmgQAAAHEDAC8Q9AAYABi39AwAABWACsAFYAKwAVgArABV4P7w+ACjpoED6ABxAwAvENgAGAAYt/QMAAAVgArABWACsAFYAKwAVeD+8uMAo6aBB9AAcQMALxCoABgAGLf0DAAAFYAKwAVgArABWACsAFXg/vcIgKOmgQu4AHEDAC8QhAAYABi39AwAABWACsAFYAKwAVgArABV4P750ECjpoEPoABxAwAvEGgAGAAYt/QMAAAVgArABWACsAFYAKwAVeD++/1Qo6aBE4gAcQMALxBQABgAGLf0DAAAFYAKwAVgArABWACsAFXg/vzvkB9DtnVA+ueCLuCjp4EAAABxAwAvEDwAGAAYt/QMAAAVgArABWACsAFYAKwAVeD+/gbQAKOngQPoAHEDAC8QLAAYABi39AwAABWACsAFYAKwAVgArABV4P7+pTYAo6eBB9AAcQMALxAgABgAGLf0DAAAFYAKwAVgArABWACsAFXg/v8NZACjp4ELuABxAwAvEBgAGAAYt/QMAAAVgArABWACsAFYAKwAVeD+/2AYAKOngQ+gAHEDAC8QEAAYABi39AwAABWACsAFYAKwAVgArABV4P7/q1CAo6eBE4gAcQMALxAQABgAGLf0DAAAFYAKwAVgArABWACsAFXg/v+rUIAfQ7Z11ueCRlCjp4EAAABxAwAvEBAAGAAYt/QMAAAVgArABWACsAFYAKwAVeD+/6tQgKOngQPoAHEDAC8QEAAYABi39AwAABWACsAFYAKwAVgArABV4P7/q1CAHFO7a5G7j7OBALeK94EB8YIBYfCBAw==';
  var withSound = 'data:video/mp4;base64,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IAcBGCAHARggBwEYIAcBGCAHAAAABkGaoCfB7AEYIAcBGCAHARggBwEYIAcBGCAHARggBwEYIAcBGCAHARggBwEYIAcBGCAHARggBwEYIAcBGCAHAAAABkGawCfB7AAAAAZBmuAnwewAAAAGQZsAJ8HsAAAABkGbICfB7AEYIAcBGCAHARggBwEYIAcAAAAGQZtAJ8HsARggBwEYIAcBGCAHARggBwEYIAcBGCAHARggBwAAAAZBm2AnwewBGCAHARggBwEYIAcBGCAHARggBwEYIAcBGCAHARggBwAAAAZBm4AnwewBGCAHARggBwEYIAcBGCAHARggBwEYIAcBGCAHARggBwAAAAZBm6AnwewBGCAHARggBwEYIAcBGCAHARggBwEYIAcBGCAHARggBwAAAAZBm8AnwewBGCAHARggBwEYIAcBGCAHARggBwEYIAcBGCAHARggBwAAAAZBm+AnwewBGCAHARggBwEYIAcBGCAHARggBwEYIAcBGCAHAAAABkGaACfB7AEYIAcBGCAHARggBwEYIAcBGCAHARggBwEYIAcBGCAHAAAABkGaICfB7AEYIAcBGCAHARggBwEYIAcBGCAHARggBwEYIAcBGCAHAAAABkGaQCPB7AEYIAcBGCAHARggBwEYIAcBGCAHARggBwEYIAcBGCAHAAAABkGaYH8HsAEYIAcBGCAHARggBwEYIAcBGCAHARggBwEYIAcBGCAH';
  function start() {
    var p = film.play();
    if (p && p.catch) p.catch(function () {});
  }
  function roll() {
    if (!film) {
      film = document.createElement('video');
      film.id = 'uyanik';
      film.muted = film.loop = true;
      ['muted', 'playsinline', 'disablepictureinpicture', 'disableremoteplayback'].forEach(function (a) { film.setAttribute(a, ''); });
      film.style.cssText = 'position:fixed;top:0;left:0;width:100%;height:100%;opacity:.01;z-index:-1;pointer-events:none';
      film.src = apple || /Firefox/.test(agent) || !film.canPlayType('video/webm') ? withSound : plain;
      film.addEventListener('error', function () { if (film.src !== withSound) { film.src = withSound; start(); } });
      film.addEventListener('timeupdate', function () { if (!film.loop && film.currentTime > 18) film.currentTime = 1; });
      document.body.appendChild(film);
    }
    if (film.paused) start();
  }
  function silent() { return Date.now() - answered > 45000; }
  function hold() {
    if (lock || asking || silent() || document.visibilityState !== 'visible') return;
    if (!navigator.wakeLock) return roll();
    asking = true;
    navigator.wakeLock.request('screen').then(function (l) {
      asking = false;
      lock = l;
      l.addEventListener('release', function () { if (lock === l) lock = null; });
    }, function () { asking = false; roll(); });
  }
  function rest() {
    if (lock) lock.release();
    if (film) film.pause();
    night.style.display = 'block';
  }
  function visible() { return document.visibilityState === 'visible'; }
  function again() { loading = true; location.reload(); }
  function leave() {
    if (!android || loading) return;
    try { ask.call(window, '/sensors.json?gizli=1', { cache: 'no-store', credentials: 'same-origin', keepalive: true }).catch(function () {}); } catch (e) {}
  }
  var turn = 0, touched = 0;
  addEventListener('touchstart', function () { touched = Date.now(); }, true);
  function redraw() {
    var all = document.getElementById('yer');
    if (!android || !visible() || !all || Date.now() - touched < 3000) return;
    root.style.backgroundColor = ++turn % 2 ? '#03051b' : '#03051a';
    all.style.display = 'none';
    all.getBoundingClientRect();
    all.style.display = '';
  }
  setInterval(redraw, 15000);
  function drawing() {
    if (!android || !visible()) { missed = 0; return; }
    if (!frame) {
      frame = true;
      missed = 0;
      requestAnimationFrame(function () { frame = stuck = false; });
      return;
    }
    if (++missed < 4 || stuck) return;
    var last = Date.now();
    try { last = Number(sessionStorage.getItem('adareva-cizim')) || 0; sessionStorage.setItem('adareva-cizim', Date.now()); } catch (e) {}
    if (Date.now() - last > 600000) again();
    else stuck = true;
  }
  window.fetch = function (url, more) {
    if (url === '/sensors.json' && stuck && location.hostname === 'localhost') return Promise.reject(new Error('nothing is drawn'));
    if (url === '/sensors.json' && android && !visible()) url += '?gizli=1';
    else if (url === '/sensors.json' && go && touch && !tapped && !full() && !alone && visible()) url += '?dokun=1';
    return ask.call(window, url, more).then(function (res) {
      if (res.headers.get('X-Adareva-Bye')) { answered = Date.now() - 45001; rest(); return res; }
      answered = Date.now();
      night.style.display = 'none';
      hold();
      var now = res.headers.get('X-Adareva-Version');
      if (now && now !== version && answered - came > 5000) again();
      return res;
    });
  };
  setInterval(function () {
    if (silent()) rest();
    drawing();
  }, 5000);
  document.addEventListener('visibilitychange', function () {
    if (visible()) setTimeout(redraw, 500);
    else leave();
    hold();
  });
  addEventListener('pagehide', leave);
  hold();
})();
