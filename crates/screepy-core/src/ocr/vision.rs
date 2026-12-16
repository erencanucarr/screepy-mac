use super::model::{self, Doc, RawWord};

pub type Unit = [f64; 4];

#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    pub text: String,
    pub line: Unit,
    pub words: Vec<Option<Unit>>,
}

const LANGUAGES: [(&str, &str); 24] = [
    ("eng", "en-US"),
    ("tur", "tr-TR"),
    ("deu", "de-DE"),
    ("fra", "fr-FR"),
    ("spa", "es-ES"),
    ("ita", "it-IT"),
    ("por", "pt-BR"),
    ("nld", "nl-NL"),
    ("pol", "pl-PL"),
    ("ces", "cs-CZ"),
    ("dan", "da-DK"),
    ("swe", "sv-SE"),
    ("nor", "nb-NO"),
    ("ron", "ro-RO"),
    ("ind", "id-ID"),
    ("msa", "ms-MY"),
    ("vie", "vi-VN"),
    ("rus", "ru-RU"),
    ("ukr", "uk-UA"),
    ("tha", "th-TH"),
    ("ara", "ar-SA"),
    ("jpn", "ja-JP"),
    ("kor", "ko-KR"),
    ("chi_sim", "zh-Hans"),
];

pub fn language(code: &str) -> Option<&'static str> {
    if code == "chi_tra" {
        return Some("zh-Hant");
    }
    LANGUAGES
        .iter()
        .find(|(tess, _)| *tess == code)
        .map(|(_, tag)| *tag)
}

pub fn languages(wanted: &[String], supported: &[String]) -> (Vec<String>, Vec<String>) {
    let mut kept = Vec::new();
    let mut missing = Vec::new();
    for code in wanted.iter().flat_map(|w| w.split('+')).map(str::trim) {
        if code.is_empty() {
            continue;
        }
        let tag = language(code).unwrap_or(code);
        let found = supported.iter().find(|s| {
            s.eq_ignore_ascii_case(tag)
                || s.split('-')
                    .next()
                    .zip(tag.split('-').next())
                    .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b) && !tag.starts_with("zh"))
        });
        match found {
            Some(tag) if !kept.contains(tag) => kept.push(tag.clone()),
            Some(_) => {}
            None => missing.push(code.to_owned()),
        }
    }
    (kept, missing)
}

pub fn turkish(tags: &[String]) -> bool {
    tags.iter()
        .any(|t| t.to_ascii_lowercase().starts_with("tr"))
}

// ---- dotted capital I

const TURKISH_ONLY: [char; 12] = ['ç', 'ğ', 'ı', 'ö', 'ş', 'ü', 'Ç', 'Ğ', 'İ', 'Ö', 'Ş', 'Ü'];
const FRONT: [char; 4] = ['e', 'i', 'ö', 'ü'];
const BACK: [char; 4] = ['a', 'ı', 'o', 'u'];

fn dotted(word: &str) -> bool {
    let mut letters = word.chars();
    if letters.next() != Some('I') {
        return false;
    }
    let rest: Vec<char> = letters.collect();
    if rest.is_empty() || rest.iter().any(|c| c.is_uppercase()) {
        return false;
    }
    rest.iter()
        .find(|c| FRONT.contains(c) || BACK.contains(c))
        .is_some_and(|c| FRONT.contains(c))
}

pub fn fix_dotted_i(line: &str) -> String {
    if !line.chars().any(|c| TURKISH_ONLY.contains(&c)) {
        return line.to_owned();
    }
    let mut out = String::with_capacity(line.len() + 4);
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        if dotted(word) {
            out.push('İ');
            out.push_str(&word[1..]);
        } else {
            out.push_str(word);
        }
        word.clear();
    };
    for c in line.chars() {
        if c.is_alphabetic() {
            word.push(c);
        } else {
            flush(&mut word, &mut out);
            out.push(c);
        }
    }
    flush(&mut word, &mut out);
    out
}

// ---- observations to the word model

fn split(line: &Unit, words: &[&str]) -> Vec<Unit> {
    let total: usize = words.iter().map(|w| w.chars().count()).sum::<usize>() + words.len() - 1;
    let step = line[2] / total.max(1) as f64;
    let mut at = 0usize;
    words
        .iter()
        .map(|w| {
            let n = w.chars().count();
            let unit = [
                line[0] + at as f64 * step,
                line[1],
                n as f64 * step,
                line[3],
            ];
            at += n + 1;
            unit
        })
        .collect()
}

pub fn raw_words(lines: &[Seen], width: f64, height: f64, turkish: bool) -> Vec<RawWord> {
    let mut out = Vec::new();
    for (row, seen) in lines.iter().enumerate() {
        let text = if turkish {
            fix_dotted_i(&seen.text)
        } else {
            seen.text.clone()
        };
        let words: Vec<&str> = text.split_whitespace().collect();
        if words.is_empty() {
            continue;
        }
        let guessed = split(&seen.line, &words);
        for (i, word) in words.iter().enumerate() {
            let unit = seen.words.get(i).copied().flatten().unwrap_or(guessed[i]);
            out.push(RawWord {
                block: 1,
                par: 1,
                line: row as i64 + 1,
                x: unit[0] * width,
                y: (1.0 - unit[1] - unit[3]) * height,
                w: unit[2] * width,
                h: unit[3] * height,
                text: (*word).to_owned(),
            });
        }
    }
    out
}

pub fn doc(lines: &[Seen], width: f64, height: f64, turkish: bool) -> Doc {
    let mut sorted = lines.to_vec();
    sorted.sort_by(|a, b| {
        let (ta, tb) = (a.line[1] + a.line[3], b.line[1] + b.line[3]);
        tb.total_cmp(&ta).then(a.line[0].total_cmp(&b.line[0]))
    });
    model::group_lines(raw_words(&sorted, width, height, turkish))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn tesseract_codes_map_to_vision_tags() {
        assert_eq!(language("tur"), Some("tr-TR"));
        assert_eq!(language("chi_tra"), Some("zh-Hant"));
        assert_eq!(language("xyz"), None);
        let supported = list(&["en-US", "tr-TR", "de-DE", "zh-Hans", "zh-Hant"]);
        let (kept, missing) = languages(&list(&["tur+eng", "tlh", "chi_tra", "eng"]), &supported);
        assert_eq!(kept, list(&["tr-TR", "en-US", "zh-Hant"]));
        assert_eq!(missing, list(&["tlh"]));
        assert!(turkish(&kept));
        assert!(!turkish(&list(&["en-US"])));
    }

    #[test]
    fn region_variants_match_by_language() {
        let supported = list(&["pt-BR", "en-US"]);
        assert_eq!(languages(&list(&["por"]), &supported).0, list(&["pt-BR"]));
        let british = list(&["en-GB"]);
        assert_eq!(languages(&list(&["eng"]), &british).0, list(&["en-GB"]));
        let simplified = list(&["zh-Hans"]);
        assert!(languages(&list(&["chi_tra"]), &simplified).0.is_empty());
    }

    #[test]
    fn a_leading_capital_i_gets_its_dot_in_turkish_lines() {
        assert_eq!(
            fix_dotted_i("Izmir ve Istanbul güzel"),
            "İzmir ve Istanbul güzel"
        );
        assert_eq!(fix_dotted_i("Iyi günler, Için"), "İyi günler, İçin");
        assert_eq!(fix_dotted_i("Ilık su içtim"), "Ilık su içtim");
        assert_eq!(fix_dotted_i("Isı ölçer"), "Isı ölçer");
        assert_eq!(fix_dotted_i("IBM ve I şöyle"), "IBM ve I şöyle");
    }

    #[test]
    fn lines_without_turkish_letters_are_left_alone() {
        assert_eq!(fix_dotted_i("Inside the Internet"), "Inside the Internet");
        assert_eq!(fix_dotted_i("It Is"), "It Is");
    }

    #[test]
    fn observations_become_top_left_pixel_words() {
        let seen = vec![
            Seen {
                text: "alt satır".into(),
                line: [0.1, 0.2, 0.4, 0.1],
                words: vec![None, None],
            },
            Seen {
                text: "Iyi günler".into(),
                line: [0.1, 0.7, 0.5, 0.1],
                words: vec![Some([0.1, 0.7, 0.15, 0.1]), Some([0.3, 0.7, 0.3, 0.1])],
            },
        ];
        let doc = doc(&seen, 1000.0, 500.0, true);
        assert_eq!(doc.all_text(), "İyi günler\nalt satır");
        let first = &doc.words[0];
        assert_eq!((first.x, first.w), (100.0, 150.0));
        assert!((first.y - 100.0).abs() < 1e-9 && (first.h - 50.0).abs() < 1e-9);
        let guessed = &doc.words[3];
        assert_eq!(guessed.text, "satır");
        assert!((guessed.x - (100.0 + 400.0 * 4.0 / 9.0)).abs() < 1e-6);
        assert!((guessed.w - 400.0 * 5.0 / 9.0).abs() < 1e-6);
        assert!((guessed.y - 350.0).abs() < 1e-9);
        let plain = super::doc(&seen, 1000.0, 500.0, false);
        assert_eq!(plain.all_text(), "Iyi günler\nalt satır");
    }
}
