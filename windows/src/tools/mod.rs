pub mod capture;
pub mod choose;
pub mod convert;
pub mod documents;
pub mod edit;
pub mod filee;
pub mod film;
pub mod libre;
pub mod marks;
pub mod media;
pub mod names;
pub mod offers;
pub mod office;
pub mod pages;
pub mod panel;
pub mod pdf;
pub mod picker;
pub mod window;
mod shade;

use capture::{Saved, Thumb};

#[derive(Debug)]
pub enum News {
    DragIn(Vec<String>),
    Files(Vec<String>),
    Known,
    Looked { of: String, bytes: u64, size: (u32, u32), pixels: Vec<u8> },
    Shots(Vec<Thumb>),
    Shot(Result<Saved, String>),
    Progress { job: u64, part: f32, step: filee::Step },
    Converted { job: u64, outcome: convert::Outcome },
    Film(film::News),
}
