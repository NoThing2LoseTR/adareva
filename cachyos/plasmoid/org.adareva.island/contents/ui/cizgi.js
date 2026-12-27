.pragma library
var bicimler = [
    {id: "cubuk", ad: "Ses dalgası"},
    {id: "dalga", ad: "Kıvrımlı çizgi"},
    {id: "ekolayzir", ad: "Ekolayzır"},
    {id: "serit", ad: "Işık şeridi"},
    {id: "nabiz", ad: "Nabız"},
    {id: "nokta", ad: "Zıplayan noktalar"},
    {id: "duz", ad: "Düz çizgi"}
];
function adi(id) {
    return (bicimler.find(b => b.id === id) || bicimler[0]).ad;
}
function sonraki(id) {
    const at = bicimler.findIndex(b => b.id === id);
    return bicimler[(at + 1) % bicimler.length].id;
}

var PARCA = 32;
function sessiz() {
    return {bands: new Array(PARCA).fill(0), loud: 0, beat: 0};
}
function oku(satir) {
    if (satir.length !== PARCA * 2 + 4) {
        return null;
    }
    const v = [];
    for (let i = 0; i < satir.length; i += 2) {
        v.push(parseInt(satir.slice(i, i + 2), 16) / 255);
    }
    return v.some(isNaN) ? null : {bands: v.slice(0, PARCA), loud: v[PARCA], beat: v[PARCA + 1]};
}
function uydur(ms) {
    const t = (ms % 1000000) / 1000;
    const beat = Math.exp(-(ms % 500) / 1000 * 7);
    const bands = [];
    for (let k = 0; k < PARCA; k++) {
        const sway = 0.27 * Math.sin(t * (1.3 + 0.17 * k) + k * 1.7) + 0.2 * Math.sin(t * (2.9 + 0.11 * k) + k * 0.9);
        bands.push(Math.min(1, Math.max(0.04, 0.36 + sway + 0.4 * beat * (1 - k / PARCA))));
    }
    return {bands: bands, loud: 0.42 + 0.28 * beat, beat: beat};
}
function gucu(s, at) {
    const x = Math.min(1, Math.max(0, at)) * (PARCA - 1);
    const i = Math.min(PARCA - 2, Math.floor(x));
    const t = x - i;
    const b = s.bands;
    const p = b[Math.max(0, i - 1)], a = b[i], c = b[i + 1], n = b[Math.min(PARCA - 1, i + 2)];
    const bend = 2 * p - 5 * a + 4 * c - n + t * (3 * (a - c) + n - p);
    return Math.min(1, Math.max(0, a + 0.5 * t * (c - p + t * bend)));
}

function hareket(calmis) {
    return {at: 0, share: calmis ? 1 : 0, phase: 0, was: 0, beats: [], ses: sessiz(), sound: sessiz()};
}
function ilerle(m, now, playing, ses) {
    const dt = m.at > 0 ? Math.max(0, now - m.at) / 1000 : 0;
    m.at = now;
    const near = Math.min(dt, 0.05);
    const to = playing ? 1 : 0;
    m.share += (to - m.share) * (1 - Math.exp(-near / 0.18));
    if (Math.abs(m.share - to) < 0.004) {
        m.share = to;
    }
    const k = 1 - Math.exp(-near * 45);
    for (let i = 0; i < PARCA; i++) {
        m.ses.bands[i] += (ses.bands[i] - m.ses.bands[i]) * k;
        m.sound.bands[i] = m.ses.bands[i] * m.share;
    }
    m.ses.loud += (ses.loud - m.ses.loud) * k;
    m.ses.beat = Math.max(ses.beat, m.ses.beat + (ses.beat - m.ses.beat) * k);
    m.sound.loud = m.ses.loud * m.share;
    m.sound.beat = m.ses.beat * m.share;
    m.phase = (m.phase + near * m.share * (3.6 + 4 * ses.loud)) % (2000 * Math.PI);
    m.beats = m.beats.map(a => a + dt).filter(a => a < 4);
    if (playing && ses.beat > m.was + 0.3) {
        m.beats = [0].concat(m.beats).slice(0, 6);
    }
    m.was = ses.beat;
}
function duruyor(m, playing) {
    return !playing && m.share === 0;
}

function tohum(ad) {
    let h = 0x811C9DC5;
    for (let i = 0; i < ad.length; i++) {
        h = Math.imul(h ^ ad.charCodeAt(i), 0x01000193) >>> 0;
    }
    return h;
}
function bicim(i, seed) {
    const turn = n => ((seed >>> n) & 255) / 255 * 2 * Math.PI;
    return Math.abs(Math.sin(i * 0.37 + turn(0)) * Math.sin(i * 0.113 + turn(8))) * (0.65 + 0.35 * Math.sin(i * 1.9 + turn(16)));
}

function bell(x) {
    return Math.exp(-x * x);
}
function kalp(x) {
    return bell((x + 0.1) * 3.2) - 0.32 * bell((x - 0.95) * 2.4) - 0.2 * bell((x + 1.05) * 2.8) + 0.16 * bell((x + 2.6) * 1.3);
}

function renk(c, a) {
    return "rgba(" + Math.round(c.r * 255) + "," + Math.round(c.g * 255) + "," + Math.round(c.b * 255) + "," + a.toFixed(3) + ")";
}
function ciz(c, w, h, g, m) {
    const played = Math.min(1, Math.max(0, g.played));
    const parlak = 0.66 + 0.34 * m.share;
    const d = {w: w, h: h, mid: h / 2, to: w * played, played: played, m: m, s: m.sound, seed: g.seed,
               dolu: renk(g.accent, parlak), bos: renk(g.text, 0.2), iz: renk(g.text, 0.18), accent: g.accent, text: g.text, parlak: parlak};
    c.lineCap = "round";
    c.lineJoin = "round";
    ({cubuk: cubuk, dalga: dalga, ekolayzir: ekolayzir, serit: serit, nabiz: nabiz, nokta: nokta, duz: duz}[g.kind] || cubuk)(c, d);
    if (g.held && ["dalga", "nabiz", "duz"].indexOf(g.kind) < 0) {
        c.fillStyle = renk(g.text, 1);
        c.beginPath();
        c.roundedRect(d.to - 1.5, 1, 3, h - 2, 1.5, 1.5);
        c.fill();
    }
}
function sira(c, d, aralik, en, sekil) {
    const n = Math.max(1, Math.round((d.w - en) / aralik));
    const adim = (d.w - en) / n;
    for (const gecen of [true, false]) {
        c.fillStyle = gecen ? d.dolu : d.bos;
        c.beginPath();
        for (let i = 0; i <= n; i++) {
            const x = i * adim;
            if ((x + en / 2 <= d.to) === gecen) {
                sekil(i, x, i / n);
            }
        }
        c.fill();
    }
}
function cubuk(c, d) {
    const W = 3.4;
    sira(c, d, 6.85, W, (i, x, u) => {
        const away = u - d.played;
        const jump = 1.6 * gucu(d.s, Math.min(1, Math.abs(away) * 1.7)) + d.s.beat * (0.14 + 0.5 * bell(away * 9)) - 0.66 * d.m.share;
        const h = Math.min(d.h, Math.max(W, (4.5 + 21 * bicim(i, d.seed)) * (1 + jump)));
        c.roundedRect(x, d.mid - h / 2, W, h, W / 2, W / 2);
    });
}
function ekolayzir(c, d) {
    const W = 5;
    const floor = d.mid + Math.min(d.h / 2, 17);
    sira(c, d, 8.2, W, (i, x, u) => {
        const h = Math.min(floor, Math.max(3, 3 + (floor - 3) * 1.12 * Math.pow(gucu(d.s, u), 1.3)));
        c.roundedRect(x, floor - h, W, h, 1.8, 1.8);
    });
}
function nokta(c, d) {
    const up = Math.max(0, d.h / 2 - 6);
    sira(c, d, 11, 5, (i, x, u) => {
        const band = gucu(d.s, Math.abs(u - 0.5) * 2);
        const hop = Math.pow(0.5 + 0.5 * Math.sin(i * 0.62 - d.m.phase * 1.35), 2);
        const y = d.mid + 4 * d.m.share - Math.min(up + 4, up * 1.75 * band * hop * d.m.share);
        const r = 1.9 + 1.7 * band + 0.5 * d.s.beat;
        c.ellipse(x + 2.5 - r, y - r, 2 * r, 2 * r);
    });
}
function cizgi(c, pts, en, renk) {
    c.strokeStyle = renk;
    c.lineWidth = en;
    c.beginPath();
    c.moveTo(pts[0][0], pts[0][1]);
    for (let i = 1; i < pts.length; i++) {
        c.lineTo(pts[i][0], pts[i][1]);
    }
    c.stroke();
}
function kalan(c, d, from) {
    const x1 = d.w - 1.5;
    if (x1 > from) {
        cizgi(c, [[from, d.mid], [x1, d.mid]], 3, d.iz);
    }
}
function yuvarlak(c, x, y, r, renk) {
    c.fillStyle = renk;
    c.beginPath();
    c.ellipse(x - r, y - r, 2 * r, 2 * r);
    c.fill();
}
function dalga(c, d) {
    const x0 = 1.5, to = x0 + (d.w - 3) * d.played, end = to - 6;
    const amp = Math.min(d.h / 2 - 2, 2.6 * d.m.share + 7 * d.s.loud + 2.4 * d.s.beat);
    if (end > x0) {
        const pts = [];
        const n = Math.max(1, Math.ceil((end - x0) / 1.5));
        for (let i = 0; i <= n; i++) {
            const x = x0 + (end - x0) * i / n;
            const k = Math.min(1, (x - x0) / 14, (end - x) / 14);
            pts.push([x, d.mid + amp * k * Math.sin((x - x0) / 21 * 2 * Math.PI - d.m.phase * 1.25)]);
        }
        cizgi(c, pts, 3, d.dolu);
    }
    kalan(c, d, to + 6);
    c.fillStyle = renk(d.text, 1);
    c.beginPath();
    c.roundedRect(to - 2, d.mid - 8, 4, 16, 2, 2);
    c.fill();
}
function serit(c, d) {
    const half = d.h / 2 - 0.5, n = Math.ceil(d.w / 3);
    const kenar = (u, k) => {
        const sway = d.m.share * (0.13 * Math.sin(u * 34 - d.m.phase * 1.1 * k) + 0.08 * Math.sin(u * 77 + d.m.phase * 1.7));
        const ends = Math.sqrt(Math.min(1, Math.min(u, 1 - u) * 14));
        return 1.5 + (half - 1.5) * Math.min(1, Math.max(0, gucu(d.s, Math.abs(u - 0.5) * 2) + sway)) * k * ends;
    };
    for (const [k, guc] of [[1, 0.26], [0.64, 0.42], [0.3, 1]]) {
        const ust = [];
        for (let i = 0; i <= n; i++) {
            ust.push(kenar(i / n, k));
        }
        for (const [from, w, renk_] of [[0, d.to, renk(d.accent, d.parlak * guc)], [d.to, d.w - d.to, renk(d.text, 0.2 * guc)]]) {
            if (w <= 0) {
                continue;
            }
            c.save();
            c.beginPath();
            c.rect(from, 0, w, d.h);
            c.clip();
            c.fillStyle = renk_;
            c.beginPath();
            c.moveTo(0, d.mid - ust[0]);
            for (let i = 1; i <= n; i++) {
                c.lineTo(i / n * d.w, d.mid - ust[i]);
            }
            for (let i = n; i >= 0; i--) {
                c.lineTo(i / n * d.w, d.mid + ust[i]);
            }
            c.closePath();
            c.fill();
            c.restore();
        }
    }
}
function nabiz(c, d) {
    const HIZ = 128, EN = 7.5;
    const x0 = 1.5, to = x0 + (d.w - 3) * d.played, high = d.h / 2 - 2;
    if (to - x0 > 1) {
        const pts = [];
        const n = Math.ceil((to - x0) / 1.5);
        for (let i = 0; i <= n; i++) {
            const x = Math.min(to, x0 + i * 1.5);
            let up = 0;
            for (const age of d.m.beats) {
                up += Math.exp(-age * 0.85) * kalp((x - (to - 13 - age * HIZ)) / EN);
            }
            const ends = Math.min(1, Math.max(0, Math.min((to - x) / 9, (x - x0) / 9)));
            pts.push([x, d.mid - high * d.m.share * ends * Math.min(1, Math.max(-0.6, up))]);
        }
        cizgi(c, pts, 2.4, d.dolu);
    }
    kalan(c, d, to + 8);
    const age = d.m.beats.length > 0 ? d.m.beats[0] : 9;
    if (age < 0.55) {
        const k = age / 0.55;
        yuvarlak(c, to, d.mid, 5 + Math.max(0, high - 4) * (1 - (1 - k) * (1 - k)), renk(d.accent, 0.26 * (1 - k) * d.m.share));
    }
    yuvarlak(c, to, d.mid, 4.6 + 2.6 * d.s.beat, d.dolu);
}
function duz(c, d) {
    const to = 2 + (d.w - 4) * d.played;
    if (to > 2.5) {
        cizgi(c, [[2, d.mid], [to, d.mid]], 4, d.dolu);
    }
    kalan(c, d, to + 8);
    yuvarlak(c, to, d.mid, 6, renk(d.text, 1));
}
