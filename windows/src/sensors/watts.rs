const INTEL: [(&str, [u16; 3]); 19] = [
    ("12900", [241, 202, 106]),
    ("12700", [190, 180, 99]),
    ("12600", [150, 117, 74]),
    ("12500", [0, 117, 74]),
    ("12400", [0, 117, 74]),
    ("12300", [0, 89, 69]),
    ("12100", [0, 89, 69]),
    ("13900", [253, 219, 106]),
    ("13700", [253, 219, 106]),
    ("13600", [181, 154, 92]),
    ("13500", [0, 154, 92]),
    ("13400", [0, 148, 82]),
    ("13100", [0, 89, 69]),
    ("14100", [0, 110, 69]),
    ("285", [250, 182, 0]),
    ("265", [250, 182, 0]),
    ("245", [159, 121, 0]),
    ("235", [0, 121, 0]),
    ("225", [0, 121, 0]),
];

const RYZEN: [(u16, &[&str]); 6] = [
    (230, &["9950X3D", "9950X", "7950X", "7900X"]),
    (162, &["9900X3D", "9850X3D", "9800X3D", "9900X", "7950X3D", "7900X3D", "7800X3D"]),
    (142, &["7700X", "7600X", "5950X", "5900X", "5900XT", "5800X", "5800XT", "5800X3D", "5700X3D", "5600X3D", "3950X", "3900X", "3900XT", "3800X", "3800XT", "2700X"]),
    (128, &["3600X", "3600XT", "2600X"]),
    (88, &["9700X", "9600X", "9600", "7900", "7700", "7600", "7600X3D", "7500F", "7400F", "8700G", "8700F", "8600G", "8500G", "8400F", "5700G", "5600G", "3700X", "3600", "3500X", "3300X", "3100", "2700", "2600"]),
    (76, &["5700X", "5600X", "5600"]),
];

pub fn most(cpu: &str) -> Option<f64> {
    let (ryzen, core, ultra) = (cpu.contains("Ryzen"), cpu.contains("Core"), cpu.contains("Ultra"));
    let amd = |word: &str| RYZEN.iter().find(|(_, all)| all.contains(&word)).map(|(w, _)| *w);
    let listed = |model: &str| {
        INTEL.iter().filter(|(n, _)| n.len() == 5 || ultra).find_map(|(n, w)| match model.strip_prefix(n)? {
            "K" | "KF" | "KS" => Some(w[0]),
            "" | "F" => Some(w[1]),
            "T" => Some(w[2]),
            _ => None,
        })
    };
    let intel = |word: &str| {
        let model = word.rsplit('-').next().unwrap_or(word);
        listed(model).or_else(|| listed(&format!("13{}", model.strip_prefix("14")?)))
    };
    let one = |word: &str| if ryzen { amd(word) } else if core { intel(word) } else { None };
    cpu.split_whitespace().find_map(one).filter(|w| *w > 0).map(f64::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_desktop_processor_is_known_by_its_name() {
        for (name, watts) in [
            ("Intel Core i7-13700KF", 253.0),
            ("Intel Core i7-13700", 219.0),
            ("Intel Core i5-13400F", 148.0),
            ("Intel Core i9-12900KS", 241.0),
            ("Intel Core i5-14500T", 92.0),
            ("Intel Core i9-14900KS", 253.0),
            ("Intel Core i3-14100F", 110.0),
            ("Intel Core Ultra 7 265K", 250.0),
            ("Intel Core Ultra 5 225F", 121.0),
            ("AMD Ryzen 7 7800X3D", 162.0),
            ("AMD Ryzen 9 9950X3D", 230.0),
            ("AMD Ryzen 5 5600X", 76.0),
            ("AMD Ryzen 5 3600", 88.0),
            ("AMD Ryzen 7 8700G w/ Radeon 780M Graphics", 88.0),
        ] {
            assert_eq!(most(name), Some(watts), "{name}");
        }
    }

    #[test]
    fn what_isnt_known_isnt_made_up() {
        for name in ["", "Intel Core i9-14900HK", "Intel Core i7-9700K", "Intel Core Ultra 7 265H", "Intel Core i5-245", "AMD Ryzen 7 7840HS", "AMD Ryzen AI 9 HX 370", "AMD Ryzen Threadripper 7960X", "Intel Xeon w5-2465X"] {
            assert_eq!(most(name), None, "{name}");
        }
    }

    #[test]
    fn no_processor_stands_there_twice() {
        let mut all: Vec<&str> = RYZEN.iter().flat_map(|(_, m)| m.iter().copied()).chain(INTEL.iter().map(|(n, _)| *n)).collect();
        let n = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), n);
    }
}
