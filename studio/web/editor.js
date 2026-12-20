"use strict";

const $ = id => document.getElementById(id);
const art = $("art"), ctx = art.getContext("2d");
const server = location.protocol === "http:" && location.hostname === "127.0.0.1";
const edition = () => $("edition").value.toLowerCase();
const message = text => $("status").textContent = text;
const rows = [];
const PAGE = 36;
let matches, page, selected, base, strokes = [], stroke, revision = 0;
const edits = ["Brightness", "Contrast", "Saturation"].map(name => {
    const label = document.createElement("label");
    const slider = document.createElement("input");
    const value = document.createElement("output");
    Object.assign(slider, {type:"range", min:0, max:200, value:100, id:name});
    label.htmlFor = name;
    label.append(name, value);
    slider.oninput = render;
    $("controls").append(label, slider);
    return {slider, value};
});

for (const pack of data.packs) {
    if (!pack.textures.length) continue;
    const name = pack.file.slice(9, -4);
    $("group").add(new Option(name, name));
    for (const key of pack.textures) rows.push({name, key});
}

function path(row) {
    return "editions/" + edition() + "/upscaled/" + edition() + "-" + row.name + "/" + row.key + ".png";
}

function list() {
    const start = page * PAGE;
    $("count").textContent = matches.length.toLocaleString();
    $("prev").disabled = page === 0;
    $("next").disabled = start + PAGE >= matches.length;
    $("page").textContent = matches.length ? (page + 1) + " / " + Math.ceil(matches.length / PAGE) : "No results";
    $("items").replaceChildren(...matches.slice(start, start + PAGE).map(row => {
        const button = document.createElement("button");
        button.classList.toggle("active", row === selected);
        const thumb = new Image();
        thumb.loading = "lazy";
        thumb.alt = "";
        thumb.src = path(row);
        const label = document.createElement("span");
        const size = document.createElement("small");
        size.textContent = row.key.split("-")[0] + " · " + row.key.slice(-5);
        label.append(row.name, size);
        button.append(thumb, label);
        button.title = row.key;
        button.onclick = () => {
            if (selected === row) return;
            $("items").querySelector(".active")?.classList.remove("active");
            button.classList.add("active");
            select(row);
        };
        return button;
    }));
}

function filter() {
    const terms = $("search").value.toLowerCase().trim().split(/\s+/);
    const group = $("group").value;
    matches = rows.filter(row => (!group || row.name === group) &&
        terms.every(term => row.name.includes(term) || row.key.includes(term)));
    page = 0;
    list();
}

function select(row) {
    const current = ++revision;
    selected = row;
    base = null;
    stroke = null;
    $("key").textContent = row.key;
    $("source").href = path(row);
    $("original").src = "originals/faithful-" + row.name + "/" + row.key + ".png";
    const [w,h] = row.key.split("-")[0].split("x").map(n => 4 * Number(n));
    art.width = w;
    art.height = h;
    $("pair").style.setProperty("--limit", (68*w/h) + "vh");
    $("size").textContent = w + " × " + h + " px";
    $("save").disabled = $("cook").disabled = true;
    message("Opening texture…");
    const image = new Image();
    image.onload = () => {
        if (current !== revision) return;
        base = image;
        reset();
    };
    image.onerror = () => {
        if (current === revision) message("Preview unavailable. Import a replacement image.");
    };
    image.src = path(row);
}

function reset() {
    strokes = [];
    stroke = null;
    edits.forEach(({slider}) => slider.value = 100);
    render();
    if (!base) return;
    $("cook").disabled = !server;
    try {
        ctx.getImageData(0,0,1,1);
        $("save").disabled = false;
        message(server ? "Ready to export or build." : "Open the local studio server to build PK4 files.");
    } catch {
        $("save").disabled = true;
        message("Browser file restrictions apply. Save the source PNG and import it to enable export, or open the local studio server.");
    }
}

function paint(line, start = 0) {
    ctx.fillStyle = line.color;
    const stamp = (x,y) => ctx.fillRect(Math.floor(x-line.size/2), Math.floor(y-line.size/2), line.size, line.size);
    for (let i=start; i<line.points.length; i++) {
        const [x,y] = line.points[i];
        const [a,b] = line.points[i-1] || [x,y];
        const steps = Math.max(1, Math.ceil(Math.max(Math.abs(x-a), Math.abs(y-b))));
        for (let j=1; j<=steps; j++) stamp(a+(x-a)*j/steps,b+(y-b)*j/steps);
    }
}

function render() {
    const [brightness, contrast, saturation] = edits.map(({slider,value}) => {
        value.textContent = slider.value + "%";
        return slider.value / 100;
    });
    $("undo").disabled = !strokes.length;
    if (!base) return;
    ctx.clearRect(0,0,art.width,art.height);
    ctx.drawImage(base,0,0,art.width,art.height);
    art.style.filter = "";
    if (brightness !== 1 || contrast !== 1 || saturation !== 1) {
        try {
            const pixels = ctx.getImageData(0,0,art.width,art.height);
            const rgb = pixels.data;
            for (let i=0; i<rgb.length; i+=4) {
                const gray = .2126*rgb[i] + .7152*rgb[i+1] + .0722*rgb[i+2];
                for (let c=i; c<i+3; c++) {
                    const value = gray + (rgb[c]-gray)*saturation;
                    rgb[c] = (value*brightness-127.5)*contrast+127.5;
                }
            }
            ctx.putImageData(pixels,0,0);
        } catch {
            art.style.filter = "brightness("+brightness+") contrast("+contrast+") saturate("+saturation+")";
        }
    }
    strokes.forEach(line => paint(line));
}

function point(event) {
    if (!stroke) return;
    const rect = art.getBoundingClientRect();
    stroke.points.push([(event.clientX-rect.left)*art.width/rect.width,(event.clientY-rect.top)*art.height/rect.height]);
    paint(stroke,stroke.points.length-1);
}

art.onpointerdown = event => {
    if (!base || !event.isPrimary || event.button !== 0) return;
    art.setPointerCapture(event.pointerId);
    stroke = {size:Number($("radius").value), color:$("color").value, points:[]};
    strokes.push(stroke);
    $("undo").disabled = false;
    point(event);
};
art.onpointermove = event => { if (event.isPrimary) point(event); };
art.onlostpointercapture = () => stroke = null;

$("file").onchange = async event => {
    const file = event.target.files[0];
    if (!file) return;
    event.target.value = "";
    const current = ++revision;
    const image = new Image();
    image.src = URL.createObjectURL(file);
    try {
        await image.decode();
        if (current !== revision) return;
        if (image.width * art.height !== image.height * art.width) {
            message("Crop or pad the image to the selected aspect ratio before import.");
            return;
        }
        base = image;
        art.width = art.width;
        reset();
        if (image.width !== art.width || image.height !== art.height) message("Imported image resized to " + $("size").textContent + ".");
    } catch {
        message("Cannot read this image.");
    } finally {
        URL.revokeObjectURL(image.src);
    }
};

async function download(pack) {
    const key = selected.key, style = edition();
    try {
        let blob = await new Promise(resolve => art.toBlob(resolve,"image/png"));
        if (!blob) throw Error("PNG encoding failed.");
        let name = key + ".png";
        if (pack) {
            if (!server) return;
            const response = await fetch("/cook/" + style + "/" + key, {method:"POST",body:blob});
            if (!response.ok) throw Error(await response.text());
            const disposition = response.headers.get("Content-Disposition") || "";
            name = disposition.match(/filename="?([^";]+)/i)?.[1] || style+"-"+key+".pk4";
            blob = await response.blob();
        }
        const link = document.createElement("a");
        link.href = URL.createObjectURL(blob);
        link.download = name;
        link.click();
        setTimeout(() => URL.revokeObjectURL(link.href),60000);
        message("Exported " + name);
    } catch (error) {
        message(error.message);
    }
}

$("pick").onclick = () => $("file").click();
$("save").onclick = () => download(false);
$("cook").onclick = () => download(true);
$("reset").onclick = reset;
$("undo").onclick = () => { strokes.pop(); render(); };
$("radius").oninput = event => $("width").textContent = event.target.value + " px";
$("split").oninput = event => $("pair").style.setProperty("--split", event.target.value + "%");
$("search").oninput = $("group").onchange = filter;
$("prev").onclick = () => { page--; list(); };
$("next").onclick = () => { page++; list(); };
$("edition").onchange = () => { select(selected); list(); };
rows.sort((a,b) => Number(b.name === "title-01") - Number(a.name === "title-01"));
select(rows.find(row => row.key === "224x128-20709d510ba24f58") || rows[0]);
filter();
