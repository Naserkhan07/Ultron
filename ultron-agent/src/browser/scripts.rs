//! The small scripts Ultron runs inside its own browser's pages.

/// Text, links, tables and form fields of the page or of one part of it.
/// Password and card fields are named but their contents are never read.
pub const EXTRACT_JS: &str = r#"(what, selector) => {
  const root = selector ? document.querySelector(selector) : document.body;
  if (!root) return 'Nothing matches ' + selector;
  const tidy = (t) => (t || '').replace(/\s+/g, ' ').trim();
  const secret = (e) => e.type === 'password' || /(^cc-|password)/.test((e.autocomplete || '').toLowerCase()) || /card.?num|cvv|cvc|security.?code/.test(((e.name || '') + ' ' + (e.id || '')).toLowerCase());
  const said = (a) => tidy(a.innerText || a.getAttribute('aria-label'));
  const parts = {
    text: () => root.innerText,
    links: () => {
      const seen = new Set();
      return [...root.querySelectorAll('a[href]')].filter((a) => said(a) && !seen.has(a.href) && seen.add(a.href)).map((a) => said(a) + ' -> ' + a.href).join('\n');
    },
    tables: () => [...root.querySelectorAll('table')].filter((t) => !t.querySelector('table')).map((t, i) => {
      const rows = [...t.rows].map((r) => [...r.cells].map((c) => tidy(c.innerText).replace(/\|/g, '/')));
      const width = Math.max(0, ...rows.map((r) => r.length));
      if (!width) return '';
      const line = (r) => '| ' + Array.from({length: width}, (_, n) => r[n] || '').join(' | ') + ' |';
      return 'Table ' + (i + 1) + (t.caption ? ': ' + tidy(t.caption.innerText) : '') + '\n' + line(rows[0]) + '\n|' + ' --- |'.repeat(width) + '\n' + rows.slice(1).map(line).join('\n');
    }).filter(Boolean).join('\n\n'),
    forms: () => [...root.querySelectorAll('input:not([type=hidden]), select, textarea')].map((e) => {
      const label = tidy(e.labels && e.labels[0] && e.labels[0].innerText) || e.getAttribute('aria-label') || e.placeholder || e.name || e.id || '(no label)';
      let value = e.value;
      if (secret(e)) value = '(hidden)';
      else if (e.type === 'checkbox' || e.type === 'radio') value = e.checked ? 'checked' : 'not checked';
      else if (e.tagName === 'SELECT') value = tidy(e.selectedOptions[0] && e.selectedOptions[0].text) + ' (choices: ' + [...e.options].slice(0, 30).map((o) => tidy(o.text)).join(', ') + ')';
      return label + ' [' + (e.type || e.tagName.toLowerCase()) + (e.required ? ', required' : '') + ']: ' + value;
    }).join('\n'),
  };
  const head = document.title + '\n' + location.href + '\n\n';
  if (what !== 'all') return head + ((parts[what] || parts.text)() || 'No ' + what + ' found.');
  return head + Object.keys(parts).map((k) => '## ' + k + '\n' + (parts[k]() || 'none')).join('\n\n');
}"#;

/// What an element is called, for the approval box.
pub const LABEL_JS: &str = r#"function() {
  const t = (this.innerText || (this.labels && this.labels[0] && this.labels[0].innerText) || this.getAttribute('aria-label') || this.placeholder || this.title || this.name || '').replace(/\s+/g, ' ').trim().slice(0, 120);
  return (this.getAttribute('role') || this.tagName.toLowerCase()) + ' "' + t + '"' + (this.href ? ' (' + String(this.href).slice(0, 160) + ')' : '');
}"#;

/// "ok", or "secret" for password and payment fields.
pub const TARGET_JS: &str = r#"function() {
  const ac = (this.autocomplete || '').toLowerCase();
  const name = ((this.name || '') + ' ' + (this.id || '')).toLowerCase();
  if (this.type === 'password' || ac.startsWith('cc-') || ac.includes('password') || /card.?num|cvv|cvc|security.?code/.test(name)) return 'secret';
  this.scrollIntoView({block: 'center'});
  return 'ok';
}"#;

/// Fill a field the way typing would, so the page's own scripts notice.
pub const FILL_JS: &str = r#"function(text) {
  this.focus();
  if (this.tagName === 'SELECT') {
    const o = [...this.options].find((o) => o.text.trim().toLowerCase() === text.trim().toLowerCase() || o.value === text);
    if (!o) throw new Error('no such choice');
    this.value = o.value;
  } else if (this.isContentEditable) {
    this.textContent = text;
  } else {
    const proto = this.tagName === 'TEXTAREA' ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
    Object.getOwnPropertyDescriptor(proto, 'value').set.call(this, text);
  }
  this.dispatchEvent(new Event('input', {bubbles: true}));
  this.dispatchEvent(new Event('change', {bubbles: true}));
}"#;

/// For the field `this`: its own names, and the labels of its form's buttons.
pub const AROUND_JS: &str = r#"function() {
    const names = (e) => ["aria-label", "placeholder", "name", "type", "title", "role"].map((a) => e.getAttribute?.(a)).filter(Boolean).join(" ");
    const say = (b) => (b.innerText || b.value || b.getAttribute("aria-label") || b.title || "").trim().slice(0, 40);
    const buttons = [...(this.form || document).querySelectorAll("button, [role=button], input[type=submit]")].slice(0, 200);
    return { field: names(this), buttons: buttons.map(say).filter(Boolean).join(" | ") };
}"#;
