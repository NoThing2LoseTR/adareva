pub mod engine;
pub mod formats;
pub mod job;
pub mod run;
pub mod table;
pub mod tasks;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Step {
    #[default]
    Converting,
    Getting(&'static str, u32),
    Unpacking,
}
