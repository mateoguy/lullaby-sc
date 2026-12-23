// Ненастоящий виджет SoundCloud. Песня номер 29 ломается, номер 31 молчит, остальные играют в сто раз быстрее жизни.
window.SC = (() => {
  const E = { READY: 'ready', PLAY: 'play', PAUSE: 'pause', FINISH: 'finish', ERROR: 'error', PLAY_PROGRESS: 'progress' };
  const FAST = 100;
  const Widget = frame => {
    const on = {}, fire = (k, d) => setTimeout(() => (on[k] || []).forEach(f => f(d)), 0);
    let id = 0, len = 30000, pos = 0, playing = false, last = 0;
    const load = u => { id = +(u.split('-').pop() || 0) || 0; len = id % 17 === 0 ? 400 : 30000 + id % 200 * 1000; pos = 0; playing = false; };
    setInterval(() => {
      if (!playing) return;
      const n = performance.now();
      pos += (n - last) * FAST; last = n;
      if (pos >= len) { playing = false; pos = len; fire(E.FINISH); } else fire(E.PLAY_PROGRESS, { currentPosition: pos });
    }, 20);
    const w = {
      bind: (k, f) => { (on[k] = on[k] || []).push(f); },
      load: (u, o) => { load(u); setTimeout(() => { o.callback && o.callback(); if (o.auto_play) w.play(); }, 8 + Math.random() * 30); },
      play: () => { if (id % 31 === 0 && id) return; if (id % 29 === 0 && id) return fire(E.ERROR); if (pos >= len) pos = 0; playing = true; last = performance.now(); fire(E.PLAY); },
      pause: () => { if (playing) { playing = false; fire(E.PAUSE); } },
      seekTo: ms => { pos = Math.max(0, Math.min(len, ms)); },
      setVolume: v => { if (!(v >= 0 && v <= 100)) throw new Error('volume ' + v); },
      getSounds: f => setTimeout(() => f([{ id: 1, title: 'из виджета', permalink_url: 'https://soundcloud.com/lab-1/song-1', duration: 31000 }, { id: 2 }]), 5),
    };
    load(decodeURIComponent((frame.src.split('#')[1] || '').split('&')[0]));
    setTimeout(() => fire(E.READY), 15);
    return w;
  };
  Widget.Events = E;
  return { Widget };
})();
