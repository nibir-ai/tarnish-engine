// A page can enqueue a URL but only the embedder can provide the response.
// The resolver table and the enqueue binding stay out of the global object.
(enqueue => {
    const requests = new Map();
    class Response {
        constructor(text, status, url) {
            this.url = url;
            this.status = status;
            this.ok = status >= 200 && status < 300;
            this.bodyUsed = false;
            this._text = text;
        }
        async text() {
            if (this.bodyUsed) throw new TypeError("Body already consumed");
            this.bodyUsed = true;
            return this._text;
        }
        async json() { return JSON.parse(await this.text()); }
    }
    globalThis.Response = Response;
    globalThis.fetch = (input, init = {}) => new Promise((resolve, reject) => {
        if (String(init.method ?? "GET").toUpperCase() !== "GET" ||
            init.body != null || init.headers != null || init.credentials === "include" ||
            init.signal?.aborted) throw new TypeError("Only anonymous GET is supported");
        const id = enqueue(String(input));
        requests.set(id, {resolve, reject});
    });
    return function deliver(id, status, url, text) {
        const entry = requests.get(id);
        if (!entry) return;
        requests.delete(id);
        if (!status) entry.reject(new TypeError("Request failed"));
        else entry.resolve(new Response(text, status, url));
    };
})
