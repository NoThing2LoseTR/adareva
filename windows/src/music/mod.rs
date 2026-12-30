pub mod apple;
pub mod ear;
pub mod empty;
pub mod line;
pub mod lyrics;
pub mod newsong;
pub mod panel;
pub mod session;
pub mod timeline;
pub mod turns;
pub mod who;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MediaSnapshot {
    pub app_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub updated_at_ms: u64,
    pub rate: f64,
    pub art: Option<std::sync::Arc<Vec<u8>>>,
    pub no_seek: bool,
    pub player: usize,
    pub players: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MusicAction {
    PlayPause,
    Next,
    Prev,
    Seek(f32),
    Switch,
}
