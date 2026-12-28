(() => {
    globalThis.self = window;
    document.defaultView = window;
    document.readyState = "loading";
    document.getElementsByTagName = tag => document.querySelectorAll(tag);
    document.getElementsByClassName = names => document.querySelectorAll("." + String(names).trim().split(/\s+/).join("."));
    document.createTextNode = text => ({
        nodeType: 3, textContent: String(text),
        toString() { return this.textContent; }
    });
    for (const method of ["info", "debug", "warn", "error"]) console[method] = console.log;
    globalThis.queueMicrotask = fn => { Promise.resolve().then(fn); };
})();
