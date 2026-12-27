.pragma library

function duz(s) {
    return String(s).replace(/</g, "‹");
}

function json(text) {
    try {
        return JSON.parse(text);
    } catch (e) {
        return null;
    }
}

function level(volume) {
    if (!volume || typeof volume !== "object") {
        return 0;
    }
    const parts = Object.keys(volume).map(k => parseInt(String(volume[k].value_percent || "0"), 10)).filter(n => !isNaN(n));
    return parts.length ? parts.reduce((a, b) => a + b, 0) / parts.length / 100 : 0;
}

function devices(text, defaultName) {
    const list = json(text);
    if (!Array.isArray(list)) {
        return [];
    }
    return list
        .filter(d => d && d.name && !/\.monitor$/.test(d.name) && [undefined, null, "", "n/a"].includes(d.monitor_of_sink))
        .map(d => ({ad: d.name, etiket: duz(d.description || d.name), varsayilan: d.name === defaultName}));
}

function streams(text) {
    const list = json(text);
    if (!Array.isArray(list)) {
        return [];
    }
    const out = [];
    for (const s of list) {
        const p = (s && s.properties) || {};
        if (p["media.role"] === "event" || p["application.id"] === "org.PulseAudio.pavucontrol") {
            continue;
        }
        const name = p["application.name"] || p["application.process.binary"] || p["media.name"] || "Uygulama";
        out.push({
            no: s.index,
            ad: duz(name),
            ne: p["media.name"] && p["media.name"] !== name ? p["media.name"] : "",
            simge: p["application.icon_name"] || String(p["application.process.binary"] || "").toLowerCase() || "audio-x-generic",
            ses: level(s.volume),
            sessiz: !!s.mute
        });
    }
    return out;
}

function bluetooth(text) {
    const v = json(text);
    const objects = v && Array.isArray(v.data) ? v.data[0] : null;
    if (!objects || typeof objects !== "object") {
        return [];
    }
    const val = (props, key) => props[key] && props[key].data !== undefined ? props[key].data : undefined;
    const out = [];
    for (const path of Object.keys(objects)) {
        const dev = objects[path]["org.bluez.Device1"];
        if (!dev || !(val(dev, "Paired") || val(dev, "Bonded"))) {
            continue;
        }
        out.push({
            yol: path,
            ad: val(dev, "Alias") || val(dev, "Name") || val(dev, "Address") || path,
            simge: val(dev, "Icon") || "bluetooth",
            bagli: val(dev, "Connected") === true,
            pil: undefined
        });
        const battery = objects[path]["org.bluez.Battery1"];
        if (battery && val(battery, "Percentage") !== undefined) {
            out[out.length - 1].pil = val(battery, "Percentage");
        }
    }
    out.sort((a, b) => (b.bagli - a.bagli) || a.ad.localeCompare(b.ad));
    return out;
}

function phones(text) {
    return String(text || "").split("\n").map(l => l.trim()).filter(l => /^[A-Za-z0-9_-]{8,} \S/.test(l)).map(l => {
        const at = l.indexOf(" ");
        return {id: l.slice(0, at), ad: l.slice(at + 1)};
    });
}
