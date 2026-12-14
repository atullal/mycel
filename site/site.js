// Offers the build for the visitor's system, opens the phone menu and runs
// the route globe (globe.js). The page works without it: the platform list
// and every link are plain HTML.

function visitorSystem() {
  const ua = navigator.userAgent;
  const platform = navigator.userAgentData?.platform || navigator.platform || '';
  if (/iPhone|iPad|iPod/.test(ua) || (/Mac/.test(platform + ua) && navigator.maxTouchPoints > 1)) return 'ios';
  if (/Android/i.test(platform + ua)) return 'android';
  if (/Windows/i.test(platform + ua)) return 'windows';
  if (/Mac/i.test(platform + ua)) return 'mac';
  if (/Linux/i.test(platform + ua) && !/CrOS|Chromium OS|Chrome OS|arm|aarch64/i.test(platform + ua)) return 'linux';
  return 'choose';
}

function pickBuild() {
  const offers = [...document.querySelectorAll('.hero [data-system]')];
  let system = visitorSystem();
  if (!offers.some(el => el.dataset.system === system)) system = 'choose';
  for (const el of offers) el.hidden = el.dataset.system !== system;
  const platforms = document.querySelector('.hero .all-platforms');
  if (platforms) platforms.hidden = system === 'choose';
  // In the download list, the visitor's row leads with a filled button.
  document.querySelector(`.build[data-system="${system}"]`)?.classList.add('yours');
}

function menu() {
  const button = document.querySelector('.menu-button');
  const nav = document.getElementById('site-nav');
  if (!button || !nav) return;
  const set = open => {
    button.setAttribute('aria-expanded', String(open));
    nav.classList.toggle('open', open);
  };
  button.addEventListener('click', () => set(button.getAttribute('aria-expanded') !== 'true'));
  nav.addEventListener('click', e => { if (e.target.closest('a')) set(false); });
  const header = button.closest('header');
  const dismiss = e => {
    if (nav.classList.contains('open') && !header.contains(e.target)) set(false);
  };
  document.addEventListener('pointerdown', dismiss);
  document.addEventListener('focusin', dismiss);
  document.addEventListener('keydown', e => {
    if (e.key === 'Escape' && nav.classList.contains('open')) { set(false); button.focus(); }
  });
}

// Plays a looping drawing while it is on screen; paused under reduced motion.
const motionPreference = matchMedia('(prefers-reduced-motion: reduce)');
function loopPlayer(figure, duration, draw) {
  const button = figure.querySelector('[data-play]');
  let elapsed = 0, previous = null, frame = 0;
  let visible = !('IntersectionObserver' in window);
  let paused = motionPreference.matches;
  const tick = now => {
    if (previous !== null) elapsed = (elapsed + now - previous) % duration;
    previous = now;
    draw(elapsed / duration);
    frame = requestAnimationFrame(tick);
  };
  function sync() {
    cancelAnimationFrame(frame);
    previous = null;
    button.hidden = false;
    button.textContent = paused ? 'Play' : 'Pause';
    button.setAttribute('aria-label', button.textContent + ' message routes animation');
    if (!paused && visible && !document.hidden) frame = requestAnimationFrame(tick);
  }
  if ('IntersectionObserver' in window) {
    new IntersectionObserver(([entry]) => { visible = entry.isIntersecting; sync(); }).observe(figure);
  }
  button.addEventListener('click', () => { paused = !paused; sync(); });
  motionPreference.addEventListener('change', () => { paused = motionPreference.matches; sync(); });
  document.addEventListener('visibilitychange', sync);
  draw(0);
  sync();
  return { get paused() { return paused; }, seek(fraction) {
    elapsed = fraction * duration;
    previous = null;
    draw(fraction);
  } };
}

// On long pages, marks the section being read in "On this page".
function scrollSpy() {
  const links = [...document.querySelectorAll('.contents a, .group-index a')];
  if (!links.length || !('IntersectionObserver' in window)) return;
  const byId = new Map(links.map(a => [decodeURIComponent(a.hash.slice(1)), a]));
  const seen = new Set();
  const observer = new IntersectionObserver(entries => {
    for (const e of entries) e.isIntersecting ? seen.add(e.target.id) : seen.delete(e.target.id);
    const current = [...byId.keys()].find(id => seen.has(id));
    if (!current) return;
    for (const a of links) a.toggleAttribute('aria-current', a === byId.get(current));
  }, { rootMargin: '0px 0px -70% 0px' });
  for (const id of byId.keys()) {
    const target = document.getElementById(id);
    if (target) observer.observe(target);
  }
}

// Start the splash without waiting for the screenshots or analytics to load.
function heroMark() {
  const mark = document.querySelector('.hero-mark');
  if (!mark) return;
  const video = mark.querySelector('video');
  if (motionPreference.matches || navigator.connection?.saveData) {
    mark.classList.add('is-still');
    return;
  }

  let settleTimer;
  let observer;
  function showStill() {
    if (mark.classList.contains('is-still')) return;
    // The browser can discard a paused video's frame when it goes offscreen.
    mark.classList.add('is-still');
    clearTimeout(settleTimer);
    observer?.disconnect();
    document.removeEventListener('visibilitychange', onVisibilityChange);
    motionPreference.removeEventListener('change', onMotionChange);
    video.onerror = null;
    video.pause();
    video.removeAttribute('src');
    video.load();
  }
  const onMotionChange = ({ matches }) => {
    if (matches) showStill();
  };
  const play = (url, next) => {
    const fail = error => {
      if (video.getAttribute('src') !== url) return;
      video.onerror = null;
      if (error?.name === 'NotAllowedError') showStill();
      else next();
    };
    video.onerror = fail;
    video.src = url;
    video.play().catch(fail);
  };
  function onVisibilityChange() {
    if (document.hidden) {
      if (video.hasAttribute('src')) showStill();
      return;
    }
    if (motionPreference.matches) {
      showStill();
      return;
    }
    video.muted = true;
    settleTimer = setTimeout(showStill, 3500);
    if (video.canPlayType('video/mp4')) play(video.dataset.mp4, () => play(video.dataset.webm, showStill));
    else play(video.dataset.webm, showStill);
  }

  video.addEventListener('playing', () => {
    clearTimeout(settleTimer);
    const duration = Number.isFinite(video.duration) ? video.duration * 1000 : 3500;
    settleTimer = setTimeout(showStill, duration + 1000);
    video.onerror = showStill;
    video.addEventListener('pause', showStill, { once: true });
  }, { once: true });
  video.addEventListener('ended', showStill, { once: true });
  if ('IntersectionObserver' in window) {
    observer = new IntersectionObserver(([entry]) => {
      if (!entry.isIntersecting) showStill();
    });
    observer.observe(mark);
  }
  motionPreference.addEventListener('change', onMotionChange);
  document.addEventListener('visibilitychange', onVisibilityChange);
  onVisibilityChange();
}

heroMark();
pickBuild();
menu();
scrollSpy();
const globe = document.querySelector('.globe');
if (globe && typeof routeDemo === 'function') routeDemo(globe);
