type QueuedRequest<T> = { result: Promise<T>; cancel: () => void };

export function createRequestQueue(limit: number) {
  let running = 0;
  const waiting: Array<() => void> = [];

  const pump = () => {
    while (running < limit && waiting.length > 0) {
      running++;
      waiting.shift()!();
    }
  };

  return function enqueue<T>(start: () => Promise<T>): QueuedRequest<T> {
    let begin = () => {};
    const result = new Promise<T>((resolve, reject) => {
      begin = () => {
        start()
          .then(resolve, reject)
          .finally(() => {
            running--;
            pump();
          });
      };
    });
    waiting.push(begin);
    pump();
    return {
      result,
      cancel: () => {
        const at = waiting.indexOf(begin);
        if (at >= 0) waiting.splice(at, 1);
      },
    };
  };
}
