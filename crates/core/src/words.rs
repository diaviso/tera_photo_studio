//! Texte simplifié pour chercher et trier : sans majuscules ni accents.

/// Lettre sans accent. Les écritures sans équivalent restent telles quelles.
fn plain(c: char) -> &'static str {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => "a",
        'ç' | 'ć' | 'č' | 'ĉ' | 'ċ' => "c",
        'ď' | 'đ' | 'ð' | 'ɗ' => "d",
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' | 'ɛ' => "e",
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
        'ĥ' | 'ħ' => "h",
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => "i",
        'ĵ' => "j",
        'ķ' | 'ƙ' => "k",
        'ĺ' | 'ļ' | 'ľ' | 'ł' => "l",
        'ñ' | 'ń' | 'ņ' | 'ň' | 'ŋ' | 'ɲ' => "n",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' | 'ɔ' => "o",
        'ŕ' | 'ŗ' | 'ř' => "r",
        'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => "s",
        'ţ' | 'ť' | 'ŧ' | 'ț' => "t",
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => "u",
        'ŵ' => "w",
        'ý' | 'ÿ' | 'ŷ' | 'ƴ' => "y",
        'ź' | 'ż' | 'ž' => "z",
        'ɓ' => "b",
        'æ' => "ae",
        'œ' => "oe",
        'ß' => "ss",
        '’' | 'ʼ' => "'",
        _ => "",
    }
}

/// « Été à Dakar » devient « ete a dakar », que les accents soient collés ou séparés.
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        // Accents écrits à part, comme sur macOS.
        if ('\u{300}'..='\u{36f}').contains(&c) {
            continue;
        }
        match plain(c) {
            "" => out.push(c),
            simple => out.push_str(simple),
        }
    }
    out
}

/// Range « photo 2 » avant « photo 10 ».
pub fn sort_key(name: &str) -> String {
    let mut out = String::new();
    let mut digits = String::new();
    let close = |digits: &mut String, out: &mut String| {
        if !digits.is_empty() {
            let short = digits.trim_start_matches('0');
            out.push_str(&format!("{short:0>12}"));
            digits.clear();
        }
    };
    for c in fold(name).chars() {
        if c.is_ascii_digit() {
            digits.push(c);
        } else {
            close(&mut digits, &mut out);
            out.push(c);
        }
    }
    close(&mut digits, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accents_and_capitals_do_not_matter() {
        assert_eq!(fold("Été à DAKAR"), "ete a dakar");
        assert_eq!(fold("E\u{301}te\u{301}"), "ete");
        assert_eq!(fold("Cœur, Ŋor, STRAẞE"), "coeur, nor, strasse");
        assert_eq!(fold("Москва 東京"), "москва 東京");
    }

    #[test]
    fn numbers_sort_like_a_person_would() {
        let mut names = [
            "photo 10.jpg",
            "Photo 2.jpg",
            "photo 02b.jpg",
            "été.jpg",
            "photo 1.jpg",
        ];
        names.sort_by_key(|n| sort_key(n));
        let want = [
            "été.jpg",
            "photo 1.jpg",
            "Photo 2.jpg",
            "photo 02b.jpg",
            "photo 10.jpg",
        ];
        assert_eq!(names, want);
    }
}
