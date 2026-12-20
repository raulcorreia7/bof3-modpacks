"use strict";

const byId = id => document.getElementById(id);
const mode = byId("mode"), item = byId("item"), search = byId("search");
const variant = byId("variant"), frame = byId("frame"), play = byId("play");
const canvases = [...document.querySelectorAll("canvas")];
const maps = new Map(data.maps.map(row => [row.area, row]));
let rows = [], matches = [], position = 0, generation = 0, timer;
const PAGE = 250;
const editions = ["Revamp", "Amber", "Jade", "Dusk"];
variant.add(new Option("Original → Faithful", "Faithful"));
for (const edition of editions) {
    variant.add(new Option("Original → " + edition, edition));
    variant.add(new Option("Faithful → " + edition, edition));
}


function link(text, href) {
    const a = document.createElement("a");
    a.href = href;
    a.textContent = text;
    byId("links").append(a);
}

function collection() {
    const category = mode.value;
    if (category === "Textures") {
        return data.packs.flatMap(pack => pack.textures.map(key => ({
            label: pack.file.slice(9, -4) + " · " + key, key, file: pack.file
        })));
    }
    if (category === "Sprites") {
        return data.sheets.map(sheet => ({label: sheet[1] + " · " + sheet[0], sheet}));
    }
    if (category === "Maps & encounters") {
        return data.maps.map(map => ({label: map.area + " · " + map.enemies.join(", "), map}));
    }
    return data.scenes.filter(([name]) => {
        if (category === "Fields") return name === "field";
        if (category === "Lighting") return name === "brightmap";
        return name !== "field" && name !== "brightmap";
    }).map(scene => {
        const [name, area, tick, asset, , , blank, , path] = scene;
        const route = name === "field" ? path.split("/")[1] : "";
        const title = tick === 56100 ? "Party menu" : asset;
        const label = [name, area, title, route, tick, blank && "black frame"].filter(Boolean).join(" · ");
        return {label, scene};
    });
}

function stop() {
    clearTimeout(timer);
    play.textContent = "Play";
}

function choose(index) {
    stop();
    position = matches.length ? (index + matches.length) % matches.length : 0;
    const start = Math.floor(position / PAGE) * PAGE;
    item.replaceChildren(...matches.slice(start, start + PAGE).map((row, i) =>
        new Option(row.label, start + i)));
    item.value = position;
    byId("count").textContent = (matches.length ? position + 1 : 0) + " / " + matches.length;
    frame.value = 0;
    draw();
}

function filter(initial = false) {
    const words = search.value.toLowerCase().trim().split(/\s+/);
    matches = rows.filter(row => words.every(word => row.label.toLowerCase().includes(word)));
    const party = matches.findIndex(row => row.scene?.[0] === "sharp" && row.scene[2] === 56100);
    choose(initial && party >= 0 ? party : 0);
}

function image(path) {
    return new Promise((resolve, reject) => {
        const img = new Image();
        img.onload = () => resolve(img);
        img.onerror = reject;
        img.src = path;
    });
}

async function pair(left, right, labels, id, rect) {
    byId("before").textContent = labels[0];
    byId("after").textContent = labels[1];
    link("Left PNG", left);
    link("Right PNG", right);
    const images = await Promise.all([image(left), image(right)]);
    if (id !== generation) return;
    canvases.forEach((canvas, i) => {
        const [x, y, width, height] = rect || [0, 0, images[i].width, images[i].height];
        canvas.width = width;
        canvas.height = height;
        const ctx = canvas.getContext("2d");
        ctx.imageSmoothingEnabled = false;
        if (i) ctx.drawImage(images[i], x, y);
        else ctx.drawImage(images[i], 0, 0, width, height);
    });
    document.querySelector("main").hidden = false;
}

function packLinks(file) {
    link(file, "editions/faithful/packs/" + file);
    for (const edition of editions) {
        const name = edition.toLowerCase();
        const other = file.replace(/^faithful-/, name + "-");
        link(other, "editions/" + name + "/packs/" + other);
    }
}

function showMap(map) {
    byId("info").textContent = map.area + " · " + map.quads + " quads · " + map.layers +
        " layers. Encounter data only. " + (map.enemies.join(", ") || "No enemies listed.");
    link("Original GLB", map.original);
    link("Remastered GLB", "maps/" + map.area + "/" + map.area + ".glb");
    if (data.materials) link("PBR preview GLB", "materials/" + map.area + ".glb");
    link("Find field shots", "#fields");
    byId("links").lastChild.onclick = event => {
        event.preventDefault();
        mode.value = "Fields";
        search.value = map.area;
        rows = collection();
        filter();
    };
    map.packs.forEach(packLinks);
}

async function sprite(sheet, id) {
    const [bank, title, source, frames] = sheet;
    frame.max = frames.length - 1;
    const n = Number(frame.value);
    const [file, x, y, w, h, ms, name] = frames[n];
    byId("step").textContent = (n + 1) + " / " + frames.length + " · " + ms + " ms · " + name;
    byId("info").textContent = title + " · Editable frame preview with source timing and offsets";
    link("Frame metadata", "frames/" + bank + "/frames.json");
    await pair(source + "/" + String(n).padStart(4, "0") + ".png",
        "frames/" + bank + "/" + file, ["Original", "4× bicubic"], id, [x, y, w, h]);
    if (id === generation && play.textContent === "Pause") {
        timer = setTimeout(() => {
            frame.value = (n + 1) % frames.length;
            draw();
        }, ms);
    }
}

async function draw() {
    const id = ++generation;
    const row = matches[position];
    const info = byId("info");
    byId("links").replaceChildren();
    byId("animation").hidden = !row?.sheet;
    variant.hidden = !row?.key;
    byId("zoom").hidden = !row || !!row.map;
    document.querySelector("footer").hidden = !row?.scene;
    document.querySelector("main").hidden = !row || !!row.map;
    info.textContent = "";
    if (!row) {
        info.textContent = "No matching records in this collection.";
        return;
    }
    try {
        if (row.map) return showMap(row.map);
        if (row.sheet) return await sprite(row.sheet, id);
        if (row.scene) {
            const [name, area, , , pct, peak, blank, a, b] = row.scene;
            const labels = name === "ultrawide" ? ["Original 21:9", "Extended 21:9"] : name === "brightmap" ? ["Radiance only", "Radiance + palette keys"] :
                [name === "field" ? "Field control · 2× internal" : "Control · 4× internal", name];
            info.textContent = pct + "% of pixels changed · Peak channel change " + peak +
                "/255" + (blank ? " · Black frame" : "");
            if (maps.has(area)) link("Area GLB", "maps/" + area + "/" + area + ".glb");
            await pair(a, b, labels, id);
        } else {
            const path = row.file.slice(0, -4) + "/" + row.key + ".png";
            const fromFaithful = variant.selectedIndex > 0 && variant.selectedIndex % 2 === 0;
            const edition = variant.value.toLowerCase();
            const a = (fromFaithful ? "editions/faithful/upscaled/" : "originals/") + path;
            const b = edition === "faithful" ? "editions/faithful/upscaled/" + path :
                "editions/" + edition + "/upscaled/" + path.replace(/^faithful-/, edition + "-");
            if (data.masks[row.key]) link("Brightmap preview", "brightmaps/" + data.masks[row.key]);
            packLinks(row.file);
            await pair(a, b, [fromFaithful ? "Faithful 4×" : "Original", variant.value + " 4×"], id);
        }
    } catch {
        if (generation !== id) return;
        stop();
        document.querySelector("main").hidden = true;
        info.textContent = "Could not load preview. Check the linked PNG files.";
    }
}

mode.onchange = () => {
    search.value = "";
    rows = collection();
    filter(mode.value === "Scenes");
};
search.oninput = () => filter();
item.onchange = () => choose(Number(item.value));
byId("prev").onclick = () => choose(position - 1);
byId("next").onclick = () => choose(position + 1);
byId("zoom").onclick = () => document.body.classList.toggle("zoom");
variant.onchange = draw;
frame.oninput = () => { stop(); draw(); };
play.onclick = () => {
    if (play.textContent === "Pause") return stop();
    play.textContent = "Pause";
    draw();
};
mode.onchange();
