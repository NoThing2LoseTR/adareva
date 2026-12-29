.pragma library
var HEPSI = [0, 0, 1, 1];
var EN_AZ = 0.04;

var BICIMLER = [["", 0], ["16:9", 16 / 9], ["9:16", 9 / 16], ["1:1", 1], ["4:5", 4 / 5]];

function arada(v, az, cok) {
    return Math.max(az, Math.min(Math.max(az, cok), v));
}
function hepsiMi(p) {
    return p[0] <= 0.0005 && p[1] <= 0.0005 && p[2] >= 0.999 && p[3] >= 0.999;
}

function sigan(oran, en, boy, p) {
    if (!(oran > 0)) {
        return HEPSI;
    }
    const k = oran * boy / en;
    const w = Math.min(1, k), h = Math.min(1, 1 / k);
    const cx = p ? p[0] + p[2] / 2 : 0.5, cy = p ? p[1] + p[3] / 2 : 0.5;
    return [arada(cx - w / 2, 0, 1 - w), arada(cy - h / 2, 0, 1 - h), w, h];
}

function tasi(p, dx, dy) {
    return [arada(p[0] + dx, 0, 1 - p[2]), arada(p[1] + dy, 0, 1 - p[3]), p[2], p[3]];
}

function cek(p, x, y, fx, fy, k) {
    let l = p[0], t = p[1], r = p[0] + p[2], b = p[1] + p[3];
    if (x < 0) {
        l = arada(fx, 0, r - EN_AZ);
    } else if (x > 0) {
        r = arada(fx, l + EN_AZ, 1);
    }
    if (y < 0) {
        t = arada(fy, 0, b - EN_AZ);
    } else if (y > 0) {
        b = arada(fy, t + EN_AZ, 1);
    }
    if (!(k > 0)) {
        return [l, t, r - l, b - t];
    }
    let w = r - l, h = b - t;
    if (x && y) {
        w = Math.max(w, h * k);
    } else if (y) {
        w = h * k;
    }
    const cx = p[0] + p[2] / 2, cy = p[1] + p[3] / 2;
    const yerEn = x < 0 ? r : x > 0 ? 1 - l : 2 * Math.min(cx, 1 - cx);
    const yerBoy = y < 0 ? b : y > 0 ? 1 - t : 2 * Math.min(cy, 1 - cy);
    w = Math.max(Math.min(w, yerEn, yerBoy * k), Math.min(EN_AZ * Math.max(1, k), yerEn, yerBoy * k));
    h = w / k;
    return [x < 0 ? r - w : x > 0 ? l : cx - w / 2, y < 0 ? b - h : y > 0 ? t : cy - h / 2, w, h];
}

function dondur(p, yon) {
    return yon > 0 ? [1 - p[1] - p[3], p[0], p[3], p[2]] : [p[1], 1 - p[0] - p[2], p[3], p[2]];
}
function aynala(p) {
    return [1 - p[0] - p[2], p[1], p[2], p[3]];
}

function iki(n) {
    return (n < 10 ? "0" : "") + n;
}
function an(s, en) {
    const t = Math.max(0, Math.round(s * 10));
    const sa = Math.floor(t / 36000), dk = Math.floor(t / 600) % 60, sn = Math.floor(t / 10) % 60;
    return (sa ? sa + ":" + iki(dk) : dk) + ":" + iki(sn) + (en ? "." : ",") + t % 10;
}
