.pragma library
var bicimler = [
    {id: "tarih"}, {id: "gun"}, {id: "kisa"}, {id: "iso"}
];
function yaz(d, bicim, dil) {
    switch (bicim) {
    case "gun":
        return d.toLocaleDateString(dil, "dddd");
    case "kisa":
        return d.toLocaleDateString(dil, "dd.MM.yyyy");
    case "iso":
        return d.toLocaleDateString(dil, "yyyy-MM-dd");
    }
    return d.toLocaleDateString(dil, dil.name.startsWith("tr") ? "d MMM ddd" : "ddd d MMM");
}
