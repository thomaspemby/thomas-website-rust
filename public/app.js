// Dark mode (remembered)
(function () {
  var saved = localStorage.getItem('theme');
  if (saved === 'dark') document.documentElement.classList.add('dark');
  var btn = document.getElementById('themeToggle');
  function sync() { if (btn) btn.textContent = document.documentElement.classList.contains('dark') ? '☀️' : '🌙'; }
  sync();
  if (btn) btn.addEventListener('click', function () {
    var dark = document.documentElement.classList.toggle('dark');
    localStorage.setItem('theme', dark ? 'dark' : 'light');
    sync();
  });
})();

// Scroll-in reveals
(function () {
  var els = document.querySelectorAll('.hero > *, .highlights a, .stop, .posts a, .places div, #map');
  els.forEach(function (el) { el.classList.add('reveal'); });
  if (!('IntersectionObserver' in window)) {
    els.forEach(function (el) { el.classList.add('shown'); });
    return;
  }
  var io = new IntersectionObserver(function (entries) {
    entries.forEach(function (e) {
      if (e.isIntersecting) { e.target.classList.add('shown'); io.unobserve(e.target); }
    });
  }, { threshold: 0.15 });
  els.forEach(function (el) { io.observe(el); });
})();

// Roadmap stops open/close
document.querySelectorAll('.stop-card').forEach(function (card) {
  card.addEventListener('click', function () { card.classList.toggle('open'); });
});

// Hero portrait gentle tilt
(function () {
  var fig = document.querySelector('.hero figure');
  if (!fig || window.matchMedia('(prefers-reduced-motion: reduce)').matches) return;
  fig.addEventListener('mousemove', function (e) {
    var r = fig.getBoundingClientRect();
    var x = (e.clientX - r.left) / r.width - 0.5;
    var y = (e.clientY - r.top) / r.height - 0.5;
    fig.style.transform = 'perspective(900px) rotateY(' + (x * 7) + 'deg) rotateX(' + (-y * 7) + 'deg)';
  });
  fig.addEventListener('mouseleave', function () { fig.style.transform = ''; });
})();
