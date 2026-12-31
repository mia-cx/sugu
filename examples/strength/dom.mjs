/** Mount one panel with a fixed set of controls. Each key keeps its element across edits. */
export function mount(root, create, preview) {
    const edits = [];
    function patch(key, tag, apply) {
        edits.push(() => {
            let node = document.getElementById(key);
            if (!node) {
                node = document.createElement(tag);
                node.id = key;
                root.append(node);
            }
            apply(node);
        });
    }

    const view = {
        slider(key, label, min, max, value) {
            patch(key, "input", input => {
                if (!input.labels.length) {
                    input.type = "range";
                    const caption = document.createElement("label");
                    caption.htmlFor = key;
                    input.before(caption);
                }
                const caption = input.labels[0];
                if (caption.textContent !== label) caption.textContent = label;
                input.min = min;
                input.max = max;
                if (input.valueAsNumber !== value) input.valueAsNumber = value;
                input.oninput = () => {
                    try {
                        render(app.update(state, key, input.valueAsNumber));
                    } catch (error) {
                        // The browser has already moved the thumb.
                        input.valueAsNumber = value;
                        throw error;
                    }
                };
            });
        },
        output(key, label, text) {
            patch(key, "output", node => {
                node.ariaLabel = label;
                if (node.value !== text) node.value = text;
            });
        },
        button(key, label) {
            patch(key, "button", button => {
                if (button.textContent !== label) button.textContent = label;
                button.onclick = () => render(app.update(state, key, 0));
            });
        },
        preview(strength) {
            edits.push(() => preview(strength));
        }
    };

    const app = create({ view });
    let state;
    function render(next) {
        edits.length = 0;
        app.view(next);
        // A panic while describing the view leaves the last good one in place.
        for (const edit of edits) edit();
        state = next;
    }
    render(app.initial());
}
