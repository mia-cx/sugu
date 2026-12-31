/** Draw the latest strength at most once per frame, always from the original pixels. */
export function picture(render, sample) {
    const source = document.querySelector("#original").getContext("2d", { willReadFrequently: true });
    const result = document.querySelector("#preview").getContext("2d");
    const file = document.querySelector("#file");
    const error = document.querySelector("[role=alert]");
    let pixels, output, strength;
    let latest = 0;
    let queued = false;

    function schedule(value) {
        strength = value;
        if (!pixels || queued) return;
        queued = true;
        requestAnimationFrame(() => {
            queued = false;
            const stride = pixels.width * 4;
            for (let y = 0; y < pixels.height; y++) {
                const start = y * stride;
                const row = pixels.data.subarray(start, start + stride);
                output.data.set(render(row, y, strength), start);
            }
            result.putImageData(output, 0, 0);
        });
    }

    async function open(url) {
        // A slower decode must not replace a more recent choice.
        const request = ++latest;
        const image = new Image();
        image.src = url;
        try {
            await image.decode();
        } catch {
            if (request === latest) error.textContent = "Couldn’t open this image. Try another file.";
            return;
        }
        if (request !== latest) return;
        error.textContent = "";
        const scale = Math.min(1, 480 / image.naturalWidth, 320 / image.naturalHeight);
        const width = Math.max(1, Math.round(image.naturalWidth * scale));
        const height = Math.max(1, Math.round(image.naturalHeight * scale));
        for (const canvas of [source.canvas, result.canvas]) {
            canvas.width = width;
            canvas.height = height;
        }
        source.drawImage(image, 0, 0, width, height);
        pixels = source.getImageData(0, 0, width, height);
        output = result.createImageData(width, height);
        schedule(strength);
    }

    document.querySelector("#open").onclick = () => file.click();
    file.onchange = async () => {
        const [chosen] = file.files;
        if (!chosen) return;
        file.value = "";
        const url = URL.createObjectURL(chosen);
        try {
            await open(url);
        } finally {
            URL.revokeObjectURL(url);
        }
    };
    open(sample);
    return schedule;
}
