export async function connectCdp(wsUrl, { timeoutMs = 20000 } = {}) {
  const ws = new WebSocket(wsUrl);
  await new Promise((resolve, reject) => {
    ws.onopen = resolve;
    ws.onerror = () => reject(new Error(`could not open the DevTools socket ${wsUrl}`));
  });
  let nextId = 1;
  const pending = new Map();
  const listeners = new Map();
  let closed = false;
  ws.onmessage = (message) => {
    const data = JSON.parse(message.data);
    if (data.id && pending.has(data.id)) {
      pending.get(data.id)(data);
      pending.delete(data.id);
      return;
    }
    for (const listener of listeners.get(data.method) ?? []) listener(data.params ?? {});
  };
  ws.onclose = () => {
    closed = true;
    for (const settle of pending.values()) settle({ error: { message: "the DevTools socket closed" } });
    pending.clear();
  };
  const send = (method, params = {}) =>
    new Promise((resolve, reject) => {
      if (closed) return reject(new Error(`CDP call '${method}' after the DevTools socket closed`));
      const id = nextId++;
      const timer = setTimeout(() => {
        pending.delete(id);
        reject(new Error(`CDP call '${method}' timed out after ${timeoutMs}ms`));
      }, timeoutMs);
      pending.set(id, (data) => {
        clearTimeout(timer);
        if (data.error) reject(new Error(`CDP call '${method}' failed: ${data.error.message}`));
        else resolve(data.result ?? {});
      });
      ws.send(JSON.stringify({ id, method, params }));
    });
  const on = (method, listener) => {
    listeners.set(method, [...(listeners.get(method) ?? []), listener]);
  };
  const close = () => {
    if (!closed) ws.close();
  };
  return { send, on, close };
}
