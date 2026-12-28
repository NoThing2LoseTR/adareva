.pragma library
function katla(s) {
    return String(s).toLowerCase().replace(/i\u0307/g, "i").replace(/ı/g, "i");
}
