(() => {
    const classes = new WeakMap(), datasets = new WeakMap();
    function classList(el) {
        const tokens = () => (el.getAttribute("class") || "").split(/\s+/).filter(Boolean);
        const write = set => el.setAttribute("class", [...set].join(" "));
        return {
            get length() { return tokens().length; },
            get value() { return el.className; },
            set value(v) { el.className = v; },
            contains(token) { return tokens().includes(String(token)); },
            item(i) { return tokens()[i] ?? null; },
            add(...values) { write(new Set([...tokens(), ...values.map(String)])); },
            remove(...values) { write(new Set(tokens().filter(t => !values.includes(t)))); },
            replace(a, b) {
                if (!this.contains(a)) return false;
                write(new Set(tokens().map(t => t === a ? b : t)));
                return true;
            },
            toggle(token, force) {
                const enable = force === undefined ? !this.contains(token) : !!force;
                if (enable) this.add(token);
                else this.remove(token);
                return enable;
            },
            [Symbol.iterator]() { return tokens()[Symbol.iterator](); },
            toString() { return el.className; }
        };
    }
    const dataKey = key => "data-" + String(key).replace(/[A-Z]/g, c => "-" + c.toLowerCase());
    function insert(el, item, first) {
        if (item instanceof Element) {
            if (first) el.__prepend(item);
            else el.__append(item);
        } else {
            const text = String(item).replace(/&/g, "&amp;").replace(/</g, "&lt;");
            el.insertAdjacentHTML(first ? "afterbegin" : "beforeend", text);
        }
    }
    class Element {
        get classList() {
            if (!classes.has(this)) classes.set(this, classList(this));
            return classes.get(this);
        }
        get dataset() {
            if (!datasets.has(this)) datasets.set(this, new Proxy(Object.create(null), {
                get: (_, key) => this.getAttribute(dataKey(key)) ?? undefined,
                set: (_, key, v) => { this.setAttribute(dataKey(key), v); return true; },
                deleteProperty: (_, key) => { this.removeAttribute(dataKey(key)); return true; }
            }));
            return datasets.get(this);
        }
        get parentNode() { return this.parentElement; }
        get ownerDocument() { return document; }
        get nodeType() { return 1; }
        get nodeName() { return this.tagName; }
        get localName() { return this.tagName.toLowerCase(); }
        get firstElementChild() { return this.children[0] || null; }
        get lastElementChild() { return this.children.at(-1) || null; }
        get childElementCount() { return this.children.length; }
        get isConnected() { return document.documentElement.contains(this); }
        hasAttribute(name) { return this.getAttribute(name) !== null; }
        toggleAttribute(name, force) {
            const enable = force === undefined ? !this.hasAttribute(name) : !!force;
            if (!enable) this.removeAttribute(name);
            else if (!this.hasAttribute(name)) this.setAttribute(name, "");
            return enable;
        }
        closest(selector) {
            for (let node = this; node; node = node.parentElement)
                if (node.matches(selector)) return node;
            return null;
        }
        contains(other) {
            for (let n = other; n; n = n.parentElement) if (n === this) return true;
            return false;
        }
        appendChild(child) { insert(this, child, false); return child; }
        append(...nodes) { for (const node of nodes) insert(this, node, false); }
        prepend(...nodes) { for (const node of nodes.reverse()) insert(this, node, true); }
        replaceChildren(...nodes) { this.textContent = ""; this.append(...nodes); }
        removeChild(child) {
            if (child.parentElement !== this) throw new Error("Not a child");
            child.remove();
            return child;
        }
    }
    for (const name of ["id","className","lang","title","href","src","alt","value","type","name","rel","target","role","placeholder"]) {
        const attr = name === "className" ? "class" : name;
        Object.defineProperty(Element.prototype, name, {
            get() { return this.getAttribute(attr) || ""; },
            set(value) { this.setAttribute(attr, value); }
        });
    }
    for (const attr of ["hidden", "disabled", "checked", "selected", "open"]) {
        Object.defineProperty(Element.prototype, attr, {
            get() { return this.hasAttribute(attr); },
            set(value) { this.toggleAttribute(attr, !!value); }
        });
    }
    globalThis.Element = globalThis.HTMLElement = Element;
    return Element.prototype;
})()
