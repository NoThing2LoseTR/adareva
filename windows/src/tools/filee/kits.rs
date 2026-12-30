use super::kit::Kit;

pub static KITS: &[Kit] = &[
    Kit { id: "filee", name: "Filee", file: "filee-2.8.0-2950a222.7z", size: 70_820_040, sha256: "2950a222242ead7b795f7b0429bfaaa33217206a8bf26d185d42f0a08884d64b", open: 237_696_463, folders: &["2.8.0"] },
    Kit { id: "ffmpeg", name: "FFmpeg", file: "ffmpeg-9.1-a1cc91d7.7z", size: 31_155_028, sha256: "a1cc91d743319f200c122147d6366f1103287dd8d98af2cb6f515181cdc73621", open: 221_044_037, folders: &["data/engines/ffmpeg"] },
    Kit { id: "pandoc", name: "Pandoc", file: "pandoc-3.14-6ec7d7cd.7z", size: 23_053_779, sha256: "6ec7d7cd4babf1b5b4c9b0573d6be4b542ed87e8f8809072849cd9c3cd80f9a0", open: 241_009_276, folders: &["data/engines/pandoc"] },
    Kit { id: "ghostscript", name: "Ghostscript", file: "ghostscript-10.08.0-8b42d842.7z", size: 12_466_918, sha256: "8b42d842e158fcd293c5e9ad7f85938d53d0a27927d038b6415235db343ecbdf", open: 25_939_112, folders: &["data/engines/ghostscript"] },
    Kit { id: "tesseract", name: "Tesseract", file: "tesseract-5.4.0-2908bf2a.7z", size: 9_572_079, sha256: "2908bf2ade61f898583c309da8dbd5ba5a614c0a4d68ed4ad885302c4927d283", open: 30_296_760, folders: &["data/engines/ocr-languages", "data/engines/tesseract"] },
];
