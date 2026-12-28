// One private listener registry per realm. Rust supplies a snapshot of the
// target-to-window path before any handler can reparent an element.
(() => {
    const registry = new WeakMap();
    const get = registry.get.bind(registry);
    const capture = options => typeof options === "boolean" ? options : !!options?.capture;

    function addEventListener(type, callback, options) {
        if (!["click","DOMContentLoaded","readystatechange","load"].includes(type)) return;
        if (typeof callback !== "function" && (!callback || typeof callback !== "object")) return;
        let lists = get(this);
        if (!lists) {
            lists = { click: [], DOMContentLoaded: [], readystatechange: [], load: [] };
            registry.set(this, lists);
        }
        const list = lists[type];
        const capturing = capture(options);
        if (list.some(l => l.callback === callback && l.capture === capturing)) return;
        list.push({ callback, capture: capturing, once: !!options?.once,
                    passive: !!options?.passive, removed: false });
    }

    function removeEventListener(type, callback, options) {
        if (!["click","DOMContentLoaded","readystatechange","load"].includes(type)) return;
        const list = get(this)?.[type];
        if (!list) return;
        const capturing = capture(options);
        const i = list.findIndex(l => l.callback === callback && l.capture === capturing);
        if (i !== -1) {
            list[i].removed = true;
            list.splice(i, 1);
        }
    }

    function dispatch(type, path) {
        let stopped = false, immediate = false, prevented = false, passive = false;
        let current = null, phase = 0;
        const event = {
            type, target: path[0], bubbles: type === "click" || type === "DOMContentLoaded", cancelable: type === "click",
            get currentTarget() { return current; },
            get eventPhase() { return phase; },
            get defaultPrevented() { return prevented; },
            preventDefault() { if (type === "click" && !passive) prevented = true; },
            stopPropagation() { stopped = true; },
            stopImmediatePropagation() { immediate = stopped = true; }
        };

        function invoke(target, capturing) {
            current = target;
            phase = target === path[0] ? 2 : capturing ? 1 : 3;
            // New listeners wait for the next phase. Removal takes effect now.
            const list = get(target)?.[type];
            if (list) {
                for (const listener of list.slice()) {
                    if (immediate) break;
                    if (listener.removed || listener.capture !== capturing) continue;
                    const callback = listener.callback;
                    if (listener.once) removeEventListener.call(target, type, callback, capturing);
                    passive = listener.passive;
                    try {
                        if (typeof callback === "function") callback.call(target, event);
                        else callback.handleEvent(event);
                    } catch (error) {
                        console.log(error);
                    } finally {
                        passive = false;
                    }
                }
            }
            if (!capturing && !immediate) {
                try {
                    const handler = target["on" + type];
                    if (typeof handler === "function" && handler.call(target, event) === false && event.cancelable)
                        prevented = true;
                } catch (error) {
                    console.log(error);
                }
            }
        }
        for (let i = path.length - 1; i >= 0 && !stopped; --i) invoke(path[i], true);
        for (let i = 0; i < (event.bubbles ? path.length : 1) && !stopped; ++i) invoke(path[i], false);
        current = null;
        phase = 0;
        return prevented;
    }
    return { addEventListener, removeEventListener, dispatch,
             hasClick() { return !!get(this)?.click.length; } };
})()
