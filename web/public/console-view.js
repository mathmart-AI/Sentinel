(function(root) {
  'use strict';

  // One DOM update per animation frame, including when reconnecting to a run.
  class SentinelConsole {
    constructor(body, {
      maxLines = 500,
      schedule = callback => requestAnimationFrame(callback),
      cancel = handle => cancelAnimationFrame(handle)
    } = {}) {
      this.body = body;
      this.maxLines = maxLines;
      this.schedule = schedule;
      this.cancel = cancel;
      this.pending = [];
      this.frame = null;
    }

    append(entry) {
      this.pending.push(entry);
      if (this.pending.length > this.maxLines) this.pending.shift();
      if (this.frame === null) this.frame = this.schedule(() => this.flush());
    }

    flush() {
      this.frame = null;
      if (!this.pending.length) return;
      const body = this.body;
      const followTail = body.children.length === 0 ||
        body.scrollHeight - body.scrollTop - body.clientHeight <= 32;
      const fragment = body.ownerDocument.createDocumentFragment();
      for (const entry of this.pending) {
        const line = body.ownerDocument.createElement('div');
        line.className = `log-line log-${entry.level}`;
        line.textContent = `[${entry.timestamp}] ${entry.message}`;
        fragment.appendChild(line);
      }
      this.pending = [];
      body.appendChild(fragment);
      while (body.children.length > this.maxLines) body.removeChild(body.firstChild);
      if (followTail) body.scrollTop = body.scrollHeight;
    }

    clear() {
      if (this.frame !== null) this.cancel(this.frame);
      this.frame = null;
      this.pending = [];
      this.body.replaceChildren();
    }
  }

  if (typeof module === 'object' && module.exports) module.exports = SentinelConsole;
  else root.SentinelConsole = SentinelConsole;
})(typeof window === 'undefined' ? globalThis : window);
