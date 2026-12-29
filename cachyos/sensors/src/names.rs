use crate::filee::tasks::{EDIT, Task};
use crate::film::plan::{Goal, Tag, side_name};
use crate::t;

pub fn label(t: &Task) -> &'static str {
    match t.id {
        "half-size" => t!("Yarı boy"),
        "double-size" => t!("İki katına büyüt"),
        "merge-images" | "merge-videos" | "merge-audio" => t!("Tek dosyada birleştir"),
        "rotate-left" | "pdf-rotate-left" => t!("Sola döndür"),
        "rotate-right" | "pdf-rotate-right" => t!("Sağa döndür"),
        "clean-picture" => t!("Konum bilgisini sil"),
        "clean-pdf" | "clean-media" => t!("Bilgilerini sil"),
        "remove-background" => t!("Arka planı sil"),
        "trim-transparent" => t!("Boş kenarları kırp"),
        "grayscale" => t!("Siyah beyaz"),
        "flip-horizontal" => t!("Aynala"),
        "video-from-images" => t!("Video yap"),
        "pdf-split" => t!("Sayfalara böl"),
        "clean-scan" => t!("Taranmış sayfayı temizle"),
        "searchable-pdf" => t!("Yazısını aranabilir yap"),
        "pdf-nup-2" => t!("Bir yaprağa iki sayfa"),
        "pdf-long-image" => t!("Tek uzun resim"),
        EDIT => t!("Videoyu düzenle"),
        "for-whatsapp" => t!("WhatsApp için"),
        "for-youtube" => t!("YouTube için"),
        "for-discord" => t!("Discord için"),
        "for-mail" => t!("E-posta için"),
        "no-sound" => t!("Sessiz"),
        "crop-video-9-16" => t!("Dik kırp (9:16)"),
        "crop-video-auto" => t!("Siyah şeritleri at"),
        "iphone-ringtone" => t!("iPhone zil sesi"),
        "zip-all" => t!("Hepsi tek ZIP"),
        _ => t!("Küçült"),
    }
}

pub fn note(t: &Task) -> Option<String> {
    match t.goal {
        None => (t.id == EDIT).then(|| t!("kırp, kes, döndür").into()),
        Some(g) => Some(match (g.mb(), g.most()) {
            (Some(mb), Some(side)) => format!("{}, {mb} MB", side_name(side)),
            (Some(mb), None) => format!("{mb} MB"),
            _ => t!("en iyi kalite").into(),
        }),
    }
}

fn tag(t: &Task) -> String {
    match t.id {
        "half-size" => t!("yarı boy"),
        "double-size" => t!("iki kat"),
        "merge-images" | "merge-videos" | "merge-audio" | "video-from-images" => t!("birleşik"),
        "rotate-left" | "rotate-right" | "pdf-rotate-left" | "pdf-rotate-right" => t!("döndürülmüş"),
        "clean-picture" | "clean-pdf" | "clean-media" | "clean-scan" => t!("temiz"),
        "remove-background" => t!("arka plansız"),
        "trim-transparent" | "crop-video-auto" => t!("kırpılmış"),
        "grayscale" => t!("siyah beyaz"),
        "flip-horizontal" => t!("aynalı"),
        "pdf-split" => t!("sayfalar"),
        "searchable-pdf" => t!("aranabilir"),
        "pdf-nup-2" => t!("ikili"),
        "pdf-long-image" => t!("uzun"),
        "no-sound" => t!("sessiz"),
        "zip-all" => t!("hepsi"),
        "crop-video-9-16" => "9x16",
        "iphone-ringtone" => "",
        _ => t!("küçük"),
    }
    .into()
}

pub fn stem(t: &Task, stem: &str) -> String {
    match tag(t) {
        word if word.is_empty() => stem.into(),
        word => format!("{stem} - {word}"),
    }
}

pub fn film_stem(tag: &Tag, stem: &str) -> String {
    let word = match tag {
        Tag::For(Goal::YouTube) => "YouTube".into(),
        Tag::For(Goal::WhatsApp) => "WhatsApp".into(),
        Tag::For(Goal::Discord) => "Discord".into(),
        Tag::For(Goal::Mail) => t!("e-posta").into(),
        Tag::For(Goal::Source) | Tag::Same => return stem.into(),
        Tag::Side(side) => side_name(*side),
        Tag::Cropped => t!("kırpılmış").into(),
        Tag::Shorter => t!("kesilmiş").into(),
        Tag::Turned => t!("döndürülmüş").into(),
        Tag::Silent => t!("sessiz").to_string(),
        Tag::Edited => t!("düzenlenmiş").into(),
    };
    format!("{stem} - {word}")
}

pub fn icon(t: &Task) -> &'static str {
    match t.id {
        "half-size" => "yari",
        "merge-images" | "merge-videos" | "merge-audio" => "birlestir",
        "rotate-left" | "pdf-rotate-left" => "sola",
        "rotate-right" | "pdf-rotate-right" => "saga",
        "clean-picture" => "konumsuz",
        "pdf-split" => "makas",
        EDIT => "kirp",
        "for-whatsapp" => "telefon",
        "for-youtube" => "oynat",
        "for-discord" => "sohbet",
        "for-mail" => "zarf",
        "no-sound" => "sessiz",
        _ => "kucult",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filee::tasks::{ALL, by_id};

    #[test]
    fn every_task_has_a_name_that_a_file_can_have_too() {
        for t in ALL {
            assert!(!label(t).is_empty());
            let name = stem(t, "a");
            assert!(name.starts_with('a') && !name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']), "{name}");
            assert_eq!(t.main && icon(t) == "kucult", t.main && t.id.starts_with("compress-"), "{}", t.id);
        }
        assert_eq!(stem(by_id("rotate-left").unwrap(), "Sahil"), "Sahil - döndürülmüş");
        assert_eq!((film_stem(&Tag::For(Goal::Discord), "Maç"), film_stem(&Tag::Side(2160), "Maç"), film_stem(&Tag::Same, "Maç")), ("Maç - Discord".into(), "Maç - 4K".into(), "Maç".into()));
        let notes = ["for-whatsapp", "for-discord", "rotate-left"].map(|id| note(by_id(id).unwrap()));
        assert_eq!(notes, [Some("720p, 64 MB".into()), Some("20 MB".into()), None]);
        assert_eq!(stem(by_id("iphone-ringtone").unwrap(), "Şarkı"), "Şarkı");
    }

    #[test]
    fn every_picture_is_one_the_island_can_draw() {
        let drawn = include_str!("../../plasmoid/org.adareva.island/contents/ui/AdarevaIcon.qml");
        for t in ALL {
            assert!(drawn.contains(&format!("\"{}\": \"M", icon(t))), "{}", icon(t));
        }
    }
}
