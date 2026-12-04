// Searchable pickers for catalog names. The list opens on focus and filters as you type;
// picking an option (click, tap or Enter) submits its form and keeps the list open for more.
// On phones the picker opens as a sheet from the bottom of the screen.
(() => {
    const escape = s => s.replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
    let count = 0;

    function setup(picker) {
        const input = picker.querySelector("input");
        const list = picker.querySelector(".picker-list");
        const form = picker.closest("form");
        list.id = `picker-${++count}`;
        input.setAttribute("aria-controls", list.id);
        list.append(document.getElementById(picker.dataset.options).content.cloneNode(true));
        const options = [...list.querySelectorAll(".picker-option")];
        options.forEach((o, i) => o.id = `${list.id}-${i}`);
        const groups = list.querySelectorAll(".picker-group");
        const empty = list.querySelector(".picker-empty");
        let active = null;

        const visible = () => options.filter(o => !o.hidden);
        const highlight = option => {
            active?.setAttribute("aria-selected", "false");
            active = option;
            option?.setAttribute("aria-selected", "true");
            option?.scrollIntoView({ block: "nearest" });
            input.setAttribute("aria-activedescendant", option?.id ?? "");
        };
        const filter = () => {
            const query = input.value.trim().toLowerCase();
            const owned = new Set(picker.dataset.owned
                ? [...document.querySelectorAll(`${picker.dataset.owned} [data-name]`)].map(e => e.dataset.name)
                : []);
            for (const o of options) {
                const name = o.dataset.name, at = name.toLowerCase().indexOf(query);
                o.hidden = at < 0;
                o.querySelector(".picker-name").innerHTML = query && at >= 0
                    ? escape(name.slice(0, at)) + `<mark>${escape(name.slice(at, at + query.length))}</mark>` + escape(name.slice(at + query.length))
                    : escape(name);
                o.classList.toggle("taken", owned.has(name));
            }
            groups.forEach(g => g.hidden = !!query);
            empty.hidden = visible().length > 0;
            highlight(visible()[0]);
        };
        const open = () => {
            picker.classList.add("open");
            input.setAttribute("aria-expanded", "true");
            filter();
        };
        const close = () => {
            picker.classList.remove("open");
            input.setAttribute("aria-expanded", "false");
        };
        const pick = option => {
            input.value = option.dataset.name;
            // A named submit button is clicked, so htmx sends its name and value.
            const button = picker.dataset.submit && form.querySelector(picker.dataset.submit);
            button ? button.click() : form.requestSubmit();
        };

        input.addEventListener("focus", open);
        input.addEventListener("input", open);
        input.addEventListener("keydown", e => {
            const shown = visible(), at = shown.indexOf(active);
            if (e.key === "ArrowDown" || e.key === "ArrowUp") {
                e.preventDefault();
                if (!picker.classList.contains("open")) return open();
                const step = e.key === "ArrowDown" ? 1 : -1;
                highlight(shown[(at + step + shown.length) % shown.length]);
            } else if (e.key === "Enter") {
                e.preventDefault();
                if (active && !active.hidden) pick(active);
            } else if (e.key === "Escape") {
                e.preventDefault(); // a search box would clear itself and reopen the list
                close();
            }
        });
        // Keep focus in the search box while picking, so the list stays open.
        list.addEventListener("mousedown", e => e.preventDefault());
        list.addEventListener("click", e => {
            const option = e.target.closest(".picker-option");
            if (option) pick(option);
        });
        picker.querySelector("[data-picker-close]").addEventListener("click", () => { close(); input.blur(); });
        picker.addEventListener("focusout", e => { if (!picker.contains(e.relatedTarget)) close(); });
        // After adding, the search box is cleared and taken names are marked.
        document.body.addEventListener("htmx:afterSettle", () => { if (picker.classList.contains("open")) filter(); });
    }

    htmx.onLoad(root => {
        const pickers = root.matches?.(".picker") ? [root] : root.querySelectorAll?.(".picker") ?? [];
        pickers.forEach(setup);
    });
})();
