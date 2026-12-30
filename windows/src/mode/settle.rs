use std::collections::BTreeMap;
use std::fmt::Debug;

pub const ON: &str = "1";
pub const OFF: &str = "0";

pub trait Settings<K> {
    fn read(&mut self, knob: K) -> Option<String>;
    fn write(&mut self, knob: K, v: &str) -> Result<(), String>;
}

pub type Changes<K> = BTreeMap<K, (String, String)>;

pub fn settle<K: Copy + Ord + Debug>(pc: &mut dyn Settings<K>, knobs: &[K], wants: impl Fn(K) -> Option<&'static str>, again: Option<K>, changes: &mut Changes<K>) -> Vec<String> {
    let mut wrong = Vec::new();
    let (wanted, others): (Vec<K>, Vec<K>) = knobs.iter().partition(|k| wants(**k).is_some());
    let left = others.into_iter().rev().filter(|k| changes.contains_key(k)).collect::<Vec<_>>();
    for knob in wanted.into_iter().chain(left) {
        let Some(now) = pc.read(knob) else { continue };
        let by_hand = |ours: &str| ours != now;
        let (was, to) = match (wants(knob), changes.get(&knob).cloned()) {
            (None, None) => continue,
            (None, Some((was, ours))) => {
                if by_hand(&ours) {
                    changes.remove(&knob);
                    continue;
                }
                (None, was)
            }
            (Some(want), Some((was, ours))) if ours == want => {
                if !(by_hand(&ours) && again == Some(knob)) {
                    continue;
                }
                (Some(was), want.to_string())
            }
            (Some(want), c) => {
                (Some(c.filter(|(_, ours)| !by_hand(ours)).map_or_else(|| now.clone(), |(was, _)| was)), want.to_string())
            }
        };
        if to != now
            && let Err(e) = pc.write(knob, &to)
        {
            wrong.push(format!("{knob:?} stays: {e}"));
            continue;
        }
        match was {
            Some(was) => changes.insert(knob, (was, to)),
            None => changes.remove(&knob),
        };
    }
    wrong
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn<M> {
    Ask,
    Back(M),
}

pub fn turned<M>(was: Option<bool>, plugged: bool, saves: bool, back: Option<M>) -> Option<Turn<M>> {
    if plugged {
        return back.map(Turn::Back);
    }
    (was == Some(true) && !saves).then_some(Turn::Ask)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Made(BTreeMap<u8, String>);

    impl Settings<u8> for Made {
        fn read(&mut self, knob: u8) -> Option<String> {
            self.0.get(&knob).cloned()
        }
        fn write(&mut self, knob: u8, v: &str) -> Result<(), String> {
            if v == "wrong" {
                return Err("no".into());
            }
            self.0.insert(knob, v.into());
            Ok(())
        }
    }

    const KNOBS: [u8; 3] = [1, 2, 3];

    fn pc() -> Made {
        Made([(1, "own"), (2, ON), (3, OFF)].map(|(k, v)| (k, v.to_string())).into())
    }

    fn game(k: u8) -> Option<&'static str> {
        [None, Some("fast"), Some(ON), Some(ON)][usize::from(k)]
    }

    fn saver(k: u8) -> Option<&'static str> {
        [None, Some("slow"), None, Some(OFF)][usize::from(k)]
    }

    fn usual(_: u8) -> Option<&'static str> {
        None
    }

    #[test]
    fn everything_comes_back_through_any_modes() {
        let (mut it, mut c) = (pc(), Changes::new());
        for wants in [game as fn(u8) -> _, saver, game, game, saver, usual] {
            assert!(settle(&mut it, &KNOBS, wants, None, &mut c).is_empty());
            for k in KNOBS {
                assert_eq!(it.0[&k], wants(k).map_or_else(|| pc().0[&k].clone(), String::from), "{k}");
            }
        }
        assert_eq!((it.0, c.len()), (pc().0, 0));
    }

    #[test]
    fn what_is_changed_by_hand_meanwhile_stays() {
        let (mut it, mut c) = (pc(), Changes::new());
        settle(&mut it, &KNOBS, game, None, &mut c);
        it.write(3, OFF).unwrap();
        settle(&mut it, &KNOBS, game, None, &mut c);
        assert_eq!(it.0[&3], OFF, "not again in the same mode");
        it.write(1, "mine").unwrap();
        settle(&mut it, &KNOBS, usual, None, &mut c);
        assert_eq!((it.0[&1].as_str(), c.len()), ("mine", 0));
        settle(&mut it, &KNOBS, game, None, &mut c);
        it.write(1, "other").unwrap();
        settle(&mut it, &KNOBS, saver, None, &mut c);
        settle(&mut it, &KNOBS, usual, None, &mut c);
        assert_eq!(it.0[&1], "other");
    }

    #[test]
    fn what_the_mode_found_as_it_wants_it_can_be_changed_by_hand_too() {
        let (mut it, mut c) = (pc(), Changes::new());
        settle(&mut it, &KNOBS, game, None, &mut c);
        assert_eq!(it.0[&2], ON, "it was so before");
        it.write(2, OFF).unwrap();
        settle(&mut it, &KNOBS, game, None, &mut c);
        settle(&mut it, &KNOBS, game, Some(3), &mut c);
        assert_eq!(it.0[&2], OFF, "the charger came, or Adareva started again");
        settle(&mut it, &KNOBS, usual, None, &mut c);
        assert_eq!((it.0[&2].as_str(), c.len()), (OFF, 0));
    }

    #[test]
    fn what_could_not_be_put_back_is_tried_again() {
        struct Stuck(Made, bool, Vec<u8>);
        impl Settings<u8> for Stuck {
            fn read(&mut self, knob: u8) -> Option<String> {
                self.0.read(knob)
            }
            fn write(&mut self, knob: u8, v: &str) -> Result<(), String> {
                self.2.push(knob);
                if self.1 { Err("busy".into()) } else { self.0.write(knob, v) }
            }
        }
        let (mut it, mut c) = (Stuck(pc(), false, Vec::new()), Changes::new());
        settle(&mut it, &KNOBS, game, None, &mut c);
        it.1 = true;
        for wants in [usual as fn(u8) -> _, saver] {
            assert_eq!(settle(&mut it, &KNOBS, wants, None, &mut c).len(), 2);
            assert_eq!(c[&1], ("own".into(), "fast".into()), "how it was isn't forgotten");
        }
        (it.1, it.2) = (false, Vec::new());
        assert!(settle(&mut it, &KNOBS, usual, None, &mut c).is_empty());
        assert_eq!((it.0.0, c.len(), it.2), (pc().0, 0, vec![3, 1]), "the last one first");
    }

    #[test]
    fn what_the_system_ended_itself_is_done_again() {
        let (mut it, mut c) = (pc(), Changes::new());
        settle(&mut it, &KNOBS, game, None, &mut c);
        it.write(3, OFF).unwrap();
        settle(&mut it, &KNOBS, game, Some(3), &mut c);
        assert_eq!(it.0[&3], ON);
        settle(&mut it, &KNOBS, usual, None, &mut c);
        assert_eq!(it.0, pc().0);
    }

    #[test]
    fn a_setting_the_pc_lacks_or_refuses_is_left_alone() {
        let (mut it, mut c) = (Made([(1, "own".to_string())].into()), Changes::new());
        assert_eq!(settle(&mut it, &KNOBS, |_| Some("wrong"), None, &mut c).len(), 1);
        assert_eq!((it.0.len(), it.0[&1].as_str(), c.len()), (1, "own", 0));
    }

    #[test]
    fn a_laptop_that_leaves_its_charger_is_asked_once() {
        let none = None::<u8>;
        assert_eq!(turned(Some(true), false, false, none), Some(Turn::Ask));
        assert_eq!(turned(Some(true), false, true, none), None, "it saves already");
        assert_eq!(turned(Some(false), false, false, none), None, "only the percent changed");
        assert_eq!(turned(None, false, false, none), None, "not at the start");
        assert_eq!(turned(Some(false), true, true, Some(7)), Some(Turn::Back(7)));
        assert_eq!(turned(None, true, true, Some(7)), Some(Turn::Back(7)), "it was off meanwhile");
        assert_eq!(turned(Some(false), true, true, none), None, "taken by hand: it stays");
    }
}
