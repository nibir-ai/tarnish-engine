// A live inline declaration view for common content-script edits. Declaration
// parsing stays in Rust so strings containing semicolons survive edits.
(() => {
    const views = new WeakMap();
    const name = key => key.replace(/[A-Z]/g, c => "-" + c.toLowerCase());
    return function style() {
        if (views.has(this)) return views.get(this);
        const element = this;
        const api = {
            get cssText() { return element.getAttribute("style") || ""; },
            set cssText(text) { element.setAttribute("style", String(text)); },
            getPropertyValue(key) { return element.__inlineStyle(String(key)); },
            setProperty(key, value, priority = "") {
                element.__inlineStyle(String(key), String(value), String(priority));
            },
            removeProperty(key) { return element.__inlineStyle(String(key), "", ""); }
        };
        const view = new Proxy(api, {
            get(target, key) {
                if (typeof key !== "string" || key in target) return target[key];
                return target.getPropertyValue(name(key));
            },
            set(target, key, value) {
                if (key === "cssText") target.cssText = value;
                else if (typeof key === "string") target.setProperty(name(key), value);
                return true;
            }
        });
        views.set(element, view);
        return view;
    };
})()
