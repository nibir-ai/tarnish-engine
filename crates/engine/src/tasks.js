// The renderer owns callbacks. Only the delay until the next task crosses IPC.
(() => {
    const jobs = new Map();
    const clock = globalThis.__monotonic;
    delete globalThis.__monotonic;
    globalThis.performance = { now: clock };
    let serial = 0;
    function schedule(callback, delay, args, interval, frame) {
        if (typeof callback !== "function") throw new TypeError("Expected a callback");
        if (jobs.size >= 512) throw new RangeError("Too many scheduled callbacks");
        delay = Math.min(2147483647, Math.max(interval || frame ? 16 : 0, Number(delay) || 0));
        jobs.set(++serial, {callback, at: clock() + delay, args, interval: interval ? delay : 0, frame});
        return serial;
    }
    globalThis.setTimeout = (fn, delay, ...args) => schedule(fn, delay, args, false, false);
    globalThis.setInterval = (fn, delay, ...args) => schedule(fn, delay, args, true, false);
    globalThis.requestAnimationFrame = fn => schedule(fn, 16, [], false, true);
    globalThis.clearTimeout = globalThis.clearInterval = globalThis.cancelAnimationFrame =
        id => { jobs.delete(Number(id)); };
    return function advance(run) {
        if (run) {
            const now = clock();
            const due = [...jobs].filter(([,job]) => job.at <= now)
                .sort((a,b) => a[1].at - b[1].at).slice(0, 64);
            for (const [id, job] of due) {
                if (!jobs.has(id)) continue;
                if (job.interval) job.at = now + job.interval;
                else jobs.delete(id);
                try {
                    job.callback.apply(window, job.frame ? [now] : job.args);
                } catch (error) { console.error(error); }
            }
            return due.length;
        }
        if (!jobs.size) return -1;
        let next = Infinity;
        for (const job of jobs.values()) next = Math.min(next, job.at);
        return Math.max(0, Math.ceil(next - clock()));
    };
})()
