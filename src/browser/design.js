// « Mode design », run in the page by src/app/browser_ui.rs a few times a second while the mode
// is on: the first time (and after each reload) it lays a sheet over the page, then each time
// it answers the element clicked since the last one, as JSON (read by design.rs), or "".
//
// The sheet takes the pointer, so the page sees neither the moves nor the clicks and a link or
// a button chosen does nothing. Styles go through `style.cssText`, which a page's content
// policy allows, where a <style> or a `style` attribute could be refused.
(() => {
  const KEY = '__orchestraDesign';

  const start = () => {
    const VIOLET = '#8B7CF6';
    const PASSWORD = 'input[type="password" i]';
    const host = document.createElement('orchestra-design');
    host.style.cssText = 'all:initial;display:block;position:fixed;inset:0;width:100vw;' +
      'height:100vh;margin:0;padding:0;border:0;background:transparent;overflow:hidden;' +
      'cursor:crosshair;z-index:2147483647';
    if (host.showPopover) host.popover = 'manual';
    const root = host.attachShadow({ mode: 'closed' });
    const add = (css) => {
      const d = document.createElement('div');
      d.style.cssText = 'position:fixed;box-sizing:border-box;pointer-events:none;' +
        'display:none;' + css;
      root.append(d);
      return d;
    };
    const over = add(`border:2px solid ${VIOLET};background:rgba(139,124,246,.18)`);
    const around = add(`border:2px solid ${VIOLET}`);
    const tag = add(`background:${VIOLET};color:#0F1012;font:600 12px/20px system-ui,sans-serif;` +
      'padding:0 6px;border-radius:4px;white-space:nowrap;max-width:100vw;overflow:hidden;' +
      'text-overflow:ellipsis');

    let on = true;
    let pointer = null; // where it is, in the page's window
    let chosen = null;
    let answer = '';

    // Above everything: a modal dialog leaves what is outside of it without the pointer.
    const lay = () => {
      const top = [...document.querySelectorAll('dialog:modal')].pop() || document.documentElement;
      if (host.parentNode !== top) top.append(host);
      if (host.showPopover && !host.matches(':popover-open')) host.showPopover();
    };
    const under = (p) =>
      p && document.elementsFromPoint(p.x, p.y).find((e) => e !== host) || null;
    const name = (e) => e.localName + (e.classList.length ? '.' + e.classList[0] : '');

    const put = (box, e) => {
      const r = e && e.isConnected ? e.getBoundingClientRect() : null;
      box.style.display = r ? 'block' : 'none';
      if (r) {
        box.style.left = r.left + 'px';
        box.style.top = r.top + 'px';
        box.style.width = r.width + 'px';
        box.style.height = r.height + 'px';
      }
      return r;
    };
    const draw = () => {
      if (!on) return;
      lay();
      const target = under(pointer);
      put(over, target === chosen ? null : target);
      const r = put(around, chosen);
      tag.style.display = r ? 'block' : 'none';
      if (r) {
        const text = `${name(chosen)} · ${Math.round(r.width)}×${Math.round(r.height)}`;
        if (tag.textContent !== text) tag.textContent = text;
        // Above the element, else under it, else inside: always in sight.
        const h = 20;
        const top = r.top >= h + 4 ? r.top - h - 4
          : r.bottom + h + 4 <= innerHeight ? r.bottom + 4 : r.top + 4;
        tag.style.top = Math.min(Math.max(top, 0), innerHeight - h) + 'px';
        tag.style.left = Math.max(0, Math.min(r.left, innerWidth - tag.offsetWidth)) + 'px';
      }
      requestAnimationFrame(draw);
    };

    // The shortest path from an id, or from as high as needed, that finds this element only.
    const selector = (e) => {
      const alone = (s) => document.querySelectorAll(s).length === 1;
      const path = [];
      for (let n = e; n; n = n.parentElement) {
        if (n.id && alone('#' + CSS.escape(n.id))) {
          path.unshift('#' + CSS.escape(n.id));
          break;
        }
        let part = CSS.escape(n.localName) +
          [...n.classList].slice(0, 2).map((c) => '.' + CSS.escape(c)).join('');
        const same = n.parentElement
          ? [...n.parentElement.children].filter((c) => c.localName === n.localName) : [n];
        if (same.filter((c) => c.matches(part)).length > 1) {
          part += `:nth-of-type(${same.indexOf(n) + 1})`;
        }
        path.unshift(part);
        if (alone(path.join(' > '))) break;
      }
      return path.join(' > ');
    };

    // A password typed may be in the page's HTML: it never leaves the page.
    const html = (e) => {
      if (e.matches(PASSWORD) || e.querySelector(PASSWORD)) {
        e = document.implementation.createHTMLDocument('').importNode(e, true);
        for (const i of [e, ...e.querySelectorAll(PASSWORD)]) {
          if (i.matches(PASSWORD)) i.removeAttribute('value');
        }
      }
      return e.outerHTML;
    };

    const pick = (e) => {
      chosen = e;
      host.remove(); // not in the HTML read
      const r = e.getBoundingClientRect();
      const css = getComputedStyle(e);
      // One character more than design.rs keeps: that is how it knows the text was cut.
      // Half a character (a pair cut in two) isn't readable there: it is replaced.
      const cut = (s, n) => String(s).slice(0, n + 1).replace(/[\uD800-\uDFFF]/gu, '\uFFFD');
      // The page's zoom gives « 15.000001px ». Only lengths: a colour may need its decimals.
      const style = (k) => css.getPropertyValue(k)
        .replace(/\d+\.\d+(?=px)/g, (n) => String(Math.round(n * 100) / 100));
      answer = JSON.stringify({
        selector: cut(selector(e), 1000),
        name: cut(name(e), 200),
        html: cut(html(e), 2048),
        width: Math.round(r.width),
        height: Math.round(r.height),
        styles: ['color', 'background-color', 'font-family', 'font-size', 'font-weight',
          'margin', 'padding', 'border-radius'].map((k) => [k, cut(style(k), 300)]),
      });
      lay();
    };

    host.addEventListener('pointermove', (e) => { pointer = { x: e.clientX, y: e.clientY }; });
    host.addEventListener('pointerleave', () => { pointer = null; });
    host.addEventListener('contextmenu', (e) => e.preventDefault());
    // The sheet doesn't take the focus from the page's field.
    host.addEventListener('mousedown', (e) => e.preventDefault());
    host.addEventListener('click', (e) => {
      e.stopPropagation();
      const target = under({ x: e.clientX, y: e.clientY });
      if (target) pick(target);
    });
    // What is under the sheet still scrolls.
    host.addEventListener('wheel', (e) => {
      e.preventDefault();
      const k = e.deltaMode ? 16 : 1;
      const by = { left: e.deltaX * k, top: e.deltaY * k, behavior: 'instant' };
      for (let n = under({ x: e.clientX, y: e.clientY }); n; n = n.parentElement) {
        const css = getComputedStyle(n);
        if (!/auto|scroll/.test(css.overflowX + css.overflowY)) continue;
        const [x, y] = [n.scrollLeft, n.scrollTop];
        n.scrollBy(by);
        if (n.scrollLeft !== x || n.scrollTop !== y) return;
      }
      window.scrollBy(by);
    }, { passive: false });

    draw();
    return {
      take: () => { const a = answer; answer = ''; return a; },
      stop: () => { on = false; host.remove(); delete window[KEY]; },
    };
  };

  let said = '';
  try {
    if (!window[KEY]) {
      Object.defineProperty(window, KEY, { value: start(), configurable: true });
    }
    said = window[KEY].take();
  } catch (e) {
    return '';
  }
  // The system's bridge brings the app down on a text it can't encode, and the page may have
  // changed any function used here: only operators check the answer, plain ASCII and short.
  if (typeof said !== 'string' || said.length > 60000) return '';
  let plain = '';
  for (let i = 0; i < said.length; i++) {
    const c = said[i];
    plain += c < '\x80' ? c : `\\u${c.charCodeAt(0).toString(16).padStart(4, '0')}`;
  }
  for (let i = 0; i < plain.length; i++) if (!(plain[i] < '\x80')) return '';
  return plain;
})()
