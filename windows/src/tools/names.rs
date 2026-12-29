use super::filee::tasks::{EDIT, Task};
use super::film::plan::{Goal, Tag, side_name};
use crate::i18n::tr;
use crate::ui::line_icon::LineIcon;

pub fn label(t: &Task) -> &'static str {
    tr(match t.id {
        "half-size" => k!("Half the size"),
        "double-size" => k!("Twice the size"),
        "merge-images" | "merge-videos" | "merge-audio" => k!("Join into one"),
        "rotate-left" | "pdf-rotate-left" => k!("Turn left"),
        "rotate-right" | "pdf-rotate-right" => k!("Turn right"),
        "clean-picture" => k!("Remove location info"),
        "clean-pdf" | "clean-media" => k!("Remove its details"),
        "remove-background" => k!("Remove the background"),
        "trim-transparent" => k!("Trim empty edges"),
        "grayscale" => k!("Black and white"),
        "flip-horizontal" => k!("Mirror"),
        "video-from-images" => k!("Make a video of them"),
        "pdf-split" => k!("A file for each page"),
        "clean-scan" => k!("Clean up a scan"),
        "searchable-pdf" => k!("Make its text searchable"),
        "pdf-nup-2" => k!("Two pages a sheet"),
        "pdf-long-image" => k!("One long picture"),
        EDIT => k!("Edit video"),
        "for-whatsapp" => k!("For WhatsApp"),
        "for-youtube" => k!("For YouTube"),
        "for-discord" => k!("For Discord"),
        "for-mail" => k!("For e-mail"),
        "no-sound" => k!("Without sound"),
        "crop-video-9-16" => k!("Crop upright (9:16)"),
        "crop-video-auto" => k!("Cut off black bars"),
        "iphone-ringtone" => k!("iPhone ringtone"),
        "zip-all" => k!("All in one ZIP"),
        _ => k!("Make smaller"),
    })
}

pub fn note(t: &Task) -> Option<String> {
    match t.goal {
        None => (t.id == EDIT).then(|| tr("crop, trim, rotate").into()),
        Some(g) => Some(match (g.mb(), g.most()) {
            (Some(mb), Some(side)) => format!("{}, {mb} MB", side_name(side)),
            (Some(mb), None) => format!("{mb} MB"),
            _ => tr("best quality").into(),
        }),
    }
}

fn tag(t: &Task) -> String {
    let word = match t.id {
        "half-size" => k!("half size"),
        "double-size" => k!("twice the size"),
        "merge-images" | "merge-videos" | "merge-audio" | "video-from-images" => k!("joined"),
        "rotate-left" | "rotate-right" | "pdf-rotate-left" | "pdf-rotate-right" => k!("turned"),
        "clean-picture" | "clean-pdf" | "clean-media" | "clean-scan" => k!("clean"),
        "remove-background" => k!("no background"),
        "trim-transparent" | "crop-video-auto" => k!("trimmed"),
        "grayscale" => k!("black and white"),
        "flip-horizontal" => k!("mirrored"),
        "pdf-split" => k!("pages"),
        "searchable-pdf" => k!("searchable"),
        "pdf-nup-2" => k!("two a sheet"),
        "pdf-long-image" => k!("long"),
        "no-sound" => k!("no sound"),
        "zip-all" => k!("all"),
        "crop-video-9-16" => return "9x16".into(),
        "iphone-ringtone" => return String::new(),
        _ => k!("smaller"),
    };
    tr(word).into()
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
        Tag::For(Goal::Mail) => tr("email").into(),
        Tag::For(Goal::Source) | Tag::Same => return stem.into(),
        Tag::Side(side) => side_name(*side),
        Tag::Cropped => tr("cropped").into(),
        Tag::Shorter => tr("shortened").into(),
        Tag::Turned => tr("turned").into(),
        Tag::Silent => tr("no sound").to_string(),
        Tag::Edited => tr("edited").into(),
    };
    format!("{stem} - {word}")
}

pub fn icon(t: &Task) -> LineIcon {
    match t.id {
        "half-size" => LineIcon::Half,
        "merge-images" | "merge-videos" | "merge-audio" => LineIcon::Join,
        "rotate-left" | "pdf-rotate-left" => LineIcon::TurnLeft,
        "rotate-right" | "pdf-rotate-right" => LineIcon::TurnRight,
        "clean-picture" => LineIcon::NoPlace,
        "pdf-split" => LineIcon::Cut,
        EDIT => LineIcon::Crop,
        "for-whatsapp" => LineIcon::Phone,
        "for-youtube" => LineIcon::PlayBox,
        "for-discord" => LineIcon::Chat,
        "for-mail" => LineIcon::Mail,
        "no-sound" => LineIcon::SpeakerOff,
        _ => LineIcon::Shrink,
    }
}

#[cfg(test)]
mod tests {
    use super::super::filee::tasks::{ALL, by_id};
    use super::*;

    #[test]
    fn every_task_has_a_name_that_a_file_can_have_too() {
        for t in ALL {
            assert!(!label(t).is_empty());
            let name = stem(t, "a");
            assert!(name.starts_with('a') && !name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']), "{name}");
            assert_eq!(t.main && icon(t) == LineIcon::Shrink, t.main && t.id.starts_with("compress-"), "{}", t.id);
        }
        assert_eq!(stem(by_id("rotate-left").unwrap(), "Beach"), "Beach - turned");
        assert_eq!((film_stem(&Tag::For(Goal::Discord), "Match"), film_stem(&Tag::Side(2160), "Match"), film_stem(&Tag::Same, "Match")), ("Match - Discord".into(), "Match - 4K".into(), "Match".into()));
        let notes = ["for-whatsapp", "for-discord", "rotate-left"].map(|id| note(by_id(id).unwrap()));
        assert_eq!(notes, [Some("720p, 64 MB".into()), Some("20 MB".into()), None]);
        assert_eq!(stem(by_id("iphone-ringtone").unwrap(), "Song"), "Song");
    }
}
