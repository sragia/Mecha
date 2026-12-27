// The connection to the backend: lines of JSON, as in docs/CONTROL-PROTOCOL.md.
// Inside the apps for macOS and Windows they go through the app; everywhere else through the local web server.

export const isNative = Boolean(window.webkit?.messageHandlers?.mecha);
let next = 1;
const waiting = new Map();
let post;

export function connect(receive, lost) {
  const take = (message) => {
    if (message.type !== 'reply') return receive(message);
    const done = waiting.get(message.id);
    waiting.delete(message.id);
    if (message.ok) done?.resolve(message.result);
    else if (done) done.reject(new Error(message.error));
  };
  const native = window.webkit?.messageHandlers?.mecha;
  if (native) {
    window.mechaReceive = take;
    window.mechaLost = lost;
    post = (message) => native.postMessage(message);
    post({ native: 'ready' });
    return;
  }
  const token = new URLSearchParams(location.search).get('token');
  const events = new EventSource(`events?token=${token}`);
  events.onmessage = (event) => take(JSON.parse(event.data));
  events.onerror = () => { events.close(); lost(); };
  post = (message) => fetch(`command?token=${token}`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(message) }).catch(lost);
}

export function useDemo(answer) {
  post = async ({ id, command, args }) => {
    const done = waiting.get(id);
    waiting.delete(id);
    try { done.resolve(await answer(command, args)); } catch (error) { done.reject(error); }
  };
}

export function ask(command, args = {}) {
  const id = next++;
  return new Promise((resolve, reject) => {
    waiting.set(id, { resolve, reject });
    post({ id, command, args });
  });
}

/** Things only the apps can do themselves. Returns false elsewhere. */
export function native(name, value) {
  const handler = window.webkit?.messageHandlers?.mecha;
  handler?.postMessage({ native: name, value });
  return Boolean(handler);
}
