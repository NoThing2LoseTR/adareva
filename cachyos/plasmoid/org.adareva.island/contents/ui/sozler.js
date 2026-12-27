.pragma library

function stamp(t) {
    const m = /^\s*(\d+)\s*:(\d+)(?:\.(\d+))?$/.exec(t);
    if (!m || Number(m[2]) >= 60) {
        return null;
    }
    return Number(m[1]) * 60000 + Number(m[2]) * 1000 + (m[3] ? Number((m[3] + "00").slice(0, 3)) : 0);
}

function parse(text) {
    const out = [];
    let offset = 0;
    for (const raw of String(text || "").replace(/^\ufeff/, "").split(/\r?\n/)) {
        const off = /^\s*\[offset:\s*([+-]?\d+)\s*\]\s*$/.exec(raw);
        if (off) {
            offset = Number(off[1]);
            continue;
        }
        let rest = raw;
        const at = [];
        for (;;) {
            const m = /^\s*\[([^\]]*)\]/.exec(rest);
            const ms = m ? stamp(m[1]) : null;
            if (ms === null) {
                break;
            }
            at.push(ms);
            rest = rest.slice(m[0].length);
        }
        for (const ms of at) {
            out.push({t: ms, s: rest.trim()});
        }
    }
    out.sort((a, b) => a.t - b.t);
    return offset === 0 ? out : out.map(l => ({t: Math.max(0, l.t - offset), s: l.s}));
}

function lineAt(lines, ms) {
    let lo = 0, hi = lines.length;
    while (lo < hi) {
        const mid = (lo + hi) >> 1;
        if (lines[mid].t <= ms) {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    return lo - 1;
}

function stripNoise(s) {
    const noise = ["official", "video", "audio", "lyric", "visuali", "remaster"];
    return String(s).replace(/\(([^)]*)\)|\[([^\]]*)\]/g, (all, a, b) => {
        const inner = (a !== undefined ? a : b).toLowerCase();
        const short = inner.split(/[^\p{L}\p{N}]+/u).some(w => w === "hd" || w === "4k" || w === "mv");
        return short || noise.some(n => inner.includes(n)) ? "" : all;
    }).split(/\s+/).filter(w => w !== "").join(" ");
}

function cleaned(title, artist) {
    let t = stripNoise(title);
    const bar = t.indexOf(" | ");
    if (bar >= 0) {
        t = t.slice(0, bar).trim();
    }
    let a = String(artist).trim().replace(/( - Topic)+$/, "");
    if (a.length > 4 && /vevo$/i.test(a)) {
        a = a.slice(0, -4).trim();
    }
    let cut = -1;
    for (const sep of [" - ", " – ", " — "]) {
        const i = t.indexOf(sep);
        if (i >= 0 && (cut < 0 || i < cut)) {
            cut = i;
        }
    }
    if (cut >= 0) {
        a = t.slice(0, cut).trim();
        t = t.slice(cut + 3).trim();
    }
    return {title: t, artist: a};
}

function synced(v) {
    const lines = v && typeof v.syncedLyrics === "string" ? parse(v.syncedLyrics) : [];
    return lines.length ? lines : null;
}

function best(hits, ms) {
    for (const h of Array.isArray(hits) ? hits : []) {
        if (ms > 0 && Math.abs((Number(h.duration) || 0) * 1000 - ms) > 3000) {
            continue;
        }
        const lines = synced(h);
        if (lines) {
            return lines;
        }
    }
    return null;
}

function look(get, song, done) {
    const e = encodeURIComponent;
    const base = "https://lrclib.net/api/";
    const search = (title, artist, next) => get(base + "search?artist_name=" + e(artist) + "&track_name=" + e(title), v => {
        const lines = best(v, song.ms);
        if (lines) {
            done(lines);
        } else {
            next();
        }
    });
    get(base + "get?artist_name=" + e(song.artist) + "&track_name=" + e(song.title) + "&album_name=" + e(song.album || "") + "&duration=" + Math.floor((song.ms || 0) / 1000), v => {
        const lines = synced(v);
        if (lines) {
            done(lines);
            return;
        }
        search(song.title, song.artist, () => {
            const c = cleaned(song.title, song.artist);
            if (c.title === "" || (c.title === song.title && c.artist === song.artist)) {
                done([]);
            } else {
                search(c.title, c.artist, () => done([]));
            }
        });
    });
}
