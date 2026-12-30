.pragma library

function duz(s) {
    return String(s).replace(/</g, "‹");
}

function resimsiz(s) {
    return String(s || "").replace(/<\s*img[^>]*>/gi, "").replace(/<(?=\s*img)/gi, "‹");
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

function words(s) {
    return String(s || "").toLowerCase().split(/[^a-z0-9]+/).filter(w => w !== "" && w !== "bin" && w !== "wrapped");
}

function playerStreams(output, who) {
    const at = String(output).lastIndexOf("\n---");
    const list = json(at < 0 ? output : output.slice(0, at));
    if (!Array.isArray(list)) {
        return null;
    }
    const parent = {};
    for (const line of (at < 0 ? "" : output.slice(at + 4)).split("\n")) {
        const [pid, up] = line.trim().split(/\s+/);
        if (up) {
            parent[pid] = up;
        }
    }
    const pids = (who.pids || []).filter(p => p > 1).map(String);
    const under = pid => {
        for (let p = String(pid || ""), n = 0; p && p !== "1" && n < 32; p = parent[p], n++) {
            if (pids.includes(p)) {
                return true;
            }
        }
        return false;
    };
    const props = s => (s && s.properties) || {};
    const sounds = list.filter(s => s && props(s)["media.role"] !== "event");
    let own = sounds.filter(s => under(props(s)["application.process.id"]));
    if (!own.length) {
        const names = (who.adlar || []).map(words).filter(w => w.length);
        own = sounds.filter(s => {
            const its = words(props(s)["application.process.binary"] || props(s)["application.name"]).join("");
            return its.length > 2 && names.some(w => w.includes(its) || w.join("") === its);
        });
    }
    const track = String(who.parca || "").trim().toLowerCase();
    const named = track.length > 2 ? own.filter(s => String(props(s)["media.name"] || "").toLowerCase().includes(track)) : [];
    const heard = who.caliyor ? own.filter(s => s.corked !== true) : [];
    own = named.length ? named : heard.length ? heard : own;
    if (!own.length) {
        return null;
    }
    return {nolar: own.map(s => s.index), ses: Math.max(...own.map(s => level(s.volume))), sessiz: own.every(s => !!s.mute)};
}

function bluetooth(text, around) {
    const v = json(text);
    const objects = v && Array.isArray(v.data) ? v.data[0] : null;
    if (!objects || typeof objects !== "object") {
        return [];
    }
    const val = (props, key) => props[key] && props[key].data !== undefined ? props[key].data : undefined;
    const out = [];
    for (const path of Object.keys(objects)) {
        const dev = objects[path]["org.bluez.Device1"];
        if (!dev || (around ? val(dev, "Paired") || val(dev, "Bonded") || val(dev, "Blocked") || !val(dev, "Name") || val(dev, "RSSI") === undefined : !(val(dev, "Paired") || val(dev, "Bonded")))) {
            continue;
        }
        out.push({
            yol: path,
            ad: val(dev, "Alias") || val(dev, "Name") || val(dev, "Address") || path,
            simge: val(dev, "Icon") || "bluetooth",
            bagli: val(dev, "Connected") === true,
            yakin: around ? val(dev, "RSSI") : 0,
            pil: undefined
        });
        const battery = objects[path]["org.bluez.Battery1"];
        if (battery && val(battery, "Percentage") !== undefined) {
            out[out.length - 1].pil = val(battery, "Percentage");
        }
    }
    out.sort((a, b) => (b.bagli - a.bagli) || (b.yakin - a.yakin) || a.ad.localeCompare(b.ad));
    return out;
}

function phones(text) {
    return String(text || "").split("\n").map(l => l.trim()).filter(l => /^[A-Za-z0-9_-]{8,} \S/.test(l)).map(l => {
        const at = l.indexOf(" ");
        return {id: l.slice(0, at), ad: l.slice(at + 1)};
    });
}

function appOfNote(apps, entry, name) {
    const plain = s => String(s || "").toLowerCase();
    const of = plain(entry).replace(/\.desktop$/, "");
    const called = plain(name);
    return (of && apps.find(a => plain(a.id) === of)) || (called && (apps.find(a => plain(a.ad) === called) || apps.find(a => plain(a.id) === called))) || null;
}

function noteActions(names, labels) {
    const said = labels ? Array.from(labels) : [];
    return (names ? Array.from(names) : []).map((id, i) => ({id: String(id), ad: String(said[i] || "").trim()}))
        .filter(a => a.ad !== "" && !["default", "close", "settings"].includes(a.id)).slice(0, 3);
}
