pub const DET: &str = "ch_PP-OCRv5_det_mobile.onnx";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Script {
    Chinese,
    Korean,
}

impl Script {
    pub fn name(self) -> &'static str {
        match self {
            Script::Chinese => "chinese",
            Script::Korean => "korean",
        }
    }

    pub fn parse(s: &str) -> Option<Script> {
        match s {
            "chinese" => Some(Script::Chinese),
            "korean" => Some(Script::Korean),
            _ => None,
        }
    }

    pub fn rec(self) -> &'static str {
        match self {
            Script::Chinese => "ch_PP-OCRv5_rec_mobile.onnx",
            Script::Korean => "korean_PP-OCRv5_rec_mobile.onnx",
        }
    }

    pub fn dict(self) -> &'static str {
        match self {
            Script::Chinese => "ppocrv5_dict.txt",
            Script::Korean => "ppocrv5_korean_dict.txt",
        }
    }

    pub fn files(self) -> [&'static str; 3] {
        [DET, self.rec(), self.dict()]
    }

    pub fn of_language(code: &str) -> Option<Script> {
        let base = code.strip_suffix("_vert").unwrap_or(code);
        match base {
            "jpn" | "chi_sim" | "chi_tra" => Some(Script::Chinese),
            "kor" => Some(Script::Korean),
            _ => None,
        }
    }

    pub fn for_languages(langs: &[String]) -> Option<Script> {
        let scripts: Vec<Script> = langs.iter().filter_map(|l| Self::of_language(l)).collect();
        if scripts.contains(&Script::Chinese) {
            Some(Script::Chinese)
        } else {
            scripts.first().copied()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn langs(l: &[&str]) -> Vec<String> {
        l.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn languages_pick_a_script() {
        assert_eq!(Script::for_languages(&langs(&["eng", "tur"])), None);
        assert_eq!(
            Script::for_languages(&langs(&["eng", "jpn_vert"])),
            Some(Script::Chinese)
        );
        assert_eq!(
            Script::for_languages(&langs(&["kor", "eng"])),
            Some(Script::Korean)
        );
        assert_eq!(
            Script::for_languages(&langs(&["kor", "chi_tra"])),
            Some(Script::Chinese)
        );
    }

    #[test]
    fn scripts_round_trip() {
        for s in [Script::Chinese, Script::Korean] {
            assert_eq!(Script::parse(s.name()), Some(s));
            assert_eq!(s.files()[0], DET);
        }
        assert_eq!(Script::parse("latin"), None);
    }
}
