//! Légende d'une photo : titre, texte, auteur, droits et mots-clés, en IPTC ou en XMP.
//!
//! Ces blocs viennent de fichiers inconnus. Rien n'y est cru : chaque longueur est contrôlée,
//! et l'XML passe par un petit analyseur qui ne connaît ni document externe, ni définition
//! d'entité. Un bloc douteux est ignoré en entier ; la photo s'ouvre quand même. Un export
//! reçoit un bloc neuf, jamais une copie du bloc d'origine : celui-ci peut contenir la
//! position, l'historique des retouches ou une vignette de la photo non traitée.

use tp_protocol::common::{DisplayText, NoteText, ShortName};
use tp_protocol::legend::Legend;

use crate::exif::Exif;

/// Un bloc plus gros n'est pas lu.
pub const MAX_BLOCK: usize = 1 << 20;
/// Caractères gardés : titre, auteur et droits ; légende ; mot-clé.
const LINE: usize = 200;
const CAPTION: usize = 4000;
const WORD: usize = 120;
const CREATORS: usize = 8;
const KEYWORDS: usize = 64;
/// Valeurs retenues avant le tri des doublons.
const MANY: usize = 512;

/// Textes tels que le fichier les donne.
#[derive(Default)]
struct Found {
    title: Option<String>,
    caption: Option<String>,
    creators: Vec<String>,
    rights: Option<String>,
    keywords: Vec<String>,
}

/// Le XMP passe d'abord, puis l'IPTC, puis l'auteur et les droits de l'EXIF. `iptc` : les
/// jeux de données, ou les blocs de Photoshop qui les contiennent.
pub fn read(iptc: &[u8], xmp: &[u8], exif: &Exif) -> Legend {
    let small = |b: &[u8]| b.len() <= MAX_BLOCK;
    let modern = Some(xmp).filter(|b| small(b)).and_then(parse);
    let modern = modern.unwrap_or_default();
    let old = match Some(iptc).filter(|b| small(b)) {
        Some(b) if b.starts_with(b"8BIM") => resource(b).map_or_else(Found::default, sets),
        Some(b) => sets(b),
        None => Found::default(),
    };
    let (artist, rights) = exif.signed();
    let first = |a: Option<String>, b: Option<String>| {
        a.and_then(|t| line(&t, LINE))
            .or_else(|| b.and_then(|t| line(&t, LINE)))
    };
    let several = |a: &[String], b: &[String], max: usize, most: usize| {
        let a = unique(a, max, most);
        if a.is_empty() {
            unique(b, max, most)
        } else {
            a
        }
    };
    let mut creators = several(&modern.creators, &old.creators, LINE, CREATORS);
    if creators.is_empty() {
        creators.extend(artist.and_then(|t| line(&t, LINE)));
    }
    let caption = modern.caption.as_deref().and_then(paragraph);
    let caption = caption.or_else(|| old.caption.as_deref().and_then(paragraph));
    let keywords = several(&modern.keywords, &old.keywords, WORD, KEYWORDS);
    Legend {
        title: first(modern.title, old.title).map(DisplayText),
        caption: caption.map(NoteText),
        creators: creators.into_iter().map(DisplayText).collect(),
        rights: first(modern.rights, first(old.rights, rights)).map(DisplayText),
        keywords: keywords.into_iter().map(ShortName).collect(),
    }
}

/// Ni commande, ni marque invisible qui retournerait le sens de lecture.
fn shown(c: char) -> bool {
    let hidden = matches!(c, '\u{feff}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    !c.is_control() && !hidden
}

fn line(text: &str, max: usize) -> Option<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let kept: String = words.join(" ").chars().filter(|c| shown(*c)).collect();
    let kept: String = kept.trim().chars().take(max).collect();
    let kept = kept.trim_end();
    (!kept.is_empty()).then(|| kept.to_owned())
}

fn paragraph(text: &str) -> Option<String> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let text = text.replace('\t', " ");
    let kept: String = text
        .chars()
        .filter(|c| *c == '\n' || shown(*c))
        .take(CAPTION)
        .collect();
    let kept = kept.trim();
    (!kept.is_empty()).then(|| kept.to_owned())
}

fn unique(from: &[String], max: usize, most: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for text in from.iter().filter_map(|t| line(t, max)) {
        if out.len() < most && !out.contains(&text) {
            out.push(text);
        }
    }
    out
}

/// Le bloc IPTC (0x0404) parmi les ressources de Photoshop.
fn resource(mut b: &[u8]) -> Option<&[u8]> {
    while let Some(rest) = b.strip_prefix(b"8BIM") {
        let id = u16::from_be_bytes(rest.get(..2)?.try_into().ok()?);
        // Nom précédé de sa longueur, le tout complété à un nombre pair d'octets.
        let at = 2 + ((usize::from(*rest.get(2)?) + 2) & !1);
        let size = u32::from_be_bytes(rest.get(at..at + 4)?.try_into().ok()?) as usize;
        let data = rest.get(at + 4..)?;
        let body = data.get(..size)?;
        if id == 0x0404 {
            return Some(body);
        }
        b = data.get(size + size % 2..)?;
    }
    None
}

/// Jeux de données IPTC : marque, groupe, numéro, longueur, valeur.
fn sets(mut b: &[u8]) -> Found {
    let (mut found, mut utf8) = (Found::default(), false);
    for _ in 0..4096 {
        let [0x1c, group, number, high, low, rest @ ..] = b else {
            break;
        };
        let size = usize::from(u16::from_be_bytes([*high, *low]));
        let (size, rest) = if size < 0x8000 {
            (size, rest)
        } else {
            // Longueur étendue : elle suit, sur le nombre d'octets annoncé.
            let digits = size - 0x8000;
            let Some((digits, rest)) = rest.split_at_checked(digits).filter(|_| digits <= 4) else {
                break;
            };
            let size = digits.iter().fold(0, |n, d| (n << 8) | usize::from(*d));
            (size, rest)
        };
        let Some((value, next)) = rest.split_at_checked(size) else {
            break;
        };
        b = next;
        let text = || western(value, utf8);
        match (*group, *number) {
            (1, 90) => utf8 = value == b"\x1b%G",
            (2, 5) => found.title = Some(text()),
            (2, 25) if found.keywords.len() < MANY => found.keywords.push(text()),
            (2, 80) if found.creators.len() < MANY => found.creators.push(text()),
            (2, 116) => found.rights = Some(text()),
            (2, 120) => found.caption = Some(text()),
            _ => {}
        }
    }
    found
}

/// Sans indication, un texte qui n'est pas de l'UTF-8 est lu en Windows-1252.
fn western(value: &[u8], utf8: bool) -> String {
    const HIGH: [char; 32] = [
        '€', '\0', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\0', 'Ž', '\0', '\0',
        '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\0', 'ž', 'Ÿ',
    ];
    if utf8 {
        return String::from_utf8_lossy(value).into_owned();
    }
    let one = |b: &u8| match b {
        0x80..=0x9f => HIGH[usize::from(b - 0x80)],
        _ => char::from(*b),
    };
    str::from_utf8(value).map_or_else(|_| value.iter().map(one).collect(), str::to_owned)
}

const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
const DC: &str = "http://purl.org/dc/elements/1.1/";
const RATING: &str = "http://ns.adobe.com/xap/1.0/";
/// Au-delà, le bloc n'est pas une légende.
const DEPTH: usize = 64;
const NODES: usize = 20_000;
const ATTRIBUTES: usize = 256;
const NAMESPACES: usize = 64;
const TEXT: usize = 64 * 1024;

#[derive(Clone, Copy, PartialEq)]
enum Name<'a> {
    Rdf(&'a str),
    Dublin(&'a str),
    Other,
}

struct Open<'a> {
    /// Nom écrit, que la balise de fin doit reprendre.
    written: &'a str,
    name: Name<'a>,
    /// Préfixes connus avant cette balise.
    spaces: usize,
}

/// Lecture en cours.
#[derive(Default)]
struct State<'a> {
    found: Found,
    /// Profondeur et nom du champ ouvert.
    field: Option<(usize, &'a str)>,
    words: String,
    /// Éléments d'une liste ; vrai : langue par défaut.
    items: Vec<(bool, String)>,
    default: bool,
}

impl State<'_> {
    fn text(&mut self, text: &str, raw: bool) -> Option<()> {
        if self.field.is_none() || self.words.len() >= TEXT {
            return Some(());
        }
        if raw {
            self.words.push_str(text);
            return Some(());
        }
        unescape(text, &mut self.words)
    }

    /// Fin de la balise `name`, qui était à la profondeur `depth`.
    fn close(&mut self, depth: usize, name: Name<'_>) {
        let Some((at, which)) = self.field else {
            return;
        };
        if name == Name::Rdf("li") && depth == at + 2 && self.items.len() < MANY {
            let words = std::mem::take(&mut self.words);
            self.items.push((self.default, words));
        }
        if depth == at {
            let mut items = std::mem::take(&mut self.items);
            if items.is_empty() {
                items.push((true, std::mem::take(&mut self.words)));
            }
            put(&mut self.found, which, items);
            self.field = None;
        }
    }
}

/// Lit les cinq champs d'un paquet XMP. `None` : ce n'est pas un XML simple et complet.
fn parse(bytes: &[u8]) -> Option<Found> {
    let text = str::from_utf8(bytes).ok()?;
    let mut rest = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut state = State::default();
    let mut open: Vec<Open<'_>> = Vec::new();
    let mut spaces: Vec<(&str, &str)> = Vec::new();
    let mut nodes = 0;
    while let Some(at) = rest.find('<') {
        let (before, tag) = rest.split_at(at);
        state.text(before, false)?;
        if let Some(t) = tag.strip_prefix("<!--") {
            rest = t.split_once("-->")?.1;
        } else if let Some(t) = tag.strip_prefix("<![CDATA[") {
            let (inside, after) = t.split_once("]]>")?;
            state.text(inside, true)?;
            rest = after;
        } else if tag.starts_with("<!") {
            // Un DOCTYPE peut définir des entités : tout le bloc est refusé.
            return None;
        } else if let Some(t) = tag.strip_prefix("<?") {
            rest = t.split_once("?>")?.1;
        } else if let Some(t) = tag.strip_prefix("</") {
            let (name, after) = t.split_once('>')?;
            rest = after;
            let last = open.pop().filter(|o| o.written == name.trim_end())?;
            state.close(open.len(), last.name);
            spaces.truncate(last.spaces);
        } else {
            nodes += 1;
            if nodes > NODES || open.len() >= DEPTH {
                return None;
            }
            let tag = Tag::read(tag.strip_prefix('<')?)?;
            rest = tag.rest;
            let known = spaces.len();
            for &(name, value) in &tag.attributes {
                match name.strip_prefix("xmlns:") {
                    Some(prefix) => spaces.push((prefix, value)),
                    None if name == "xmlns" => spaces.push(("", value)),
                    None => {}
                }
            }
            if spaces.len() > NAMESPACES {
                return None;
            }
            let name = resolve(tag.name, &spaces);
            let above = |n: usize| open.len().checked_sub(n).map(|i| open[i].name);
            let (rdf, described) = (Some(Name::Rdf("RDF")), Name::Rdf("Description"));
            if name == described && above(1) == rdf {
                // Une valeur simple peut être écrite en attribut.
                for &(name, value) in &tag.attributes {
                    // Sans préfixe, un attribut n'appartient à aucun vocabulaire.
                    if name.contains(':')
                        && let Name::Dublin(which) = resolve(name, &spaces)
                    {
                        let mut text = String::new();
                        unescape(value, &mut text)?;
                        put(&mut state.found, which, vec![(true, text)]);
                    }
                }
            }
            match (name, state.field) {
                (Name::Dublin(which), None) if above(1) == Some(described) && above(2) == rdf => {
                    state.field = Some((open.len(), which));
                    state.words.clear();
                }
                (Name::Rdf("li"), Some((depth, _))) if open.len() == depth + 2 => {
                    state.words.clear();
                    let language = tag.attributes.iter().find(|a| a.0 == "xml:lang");
                    state.default = language.is_none_or(|a| a.1 == "x-default");
                }
                _ => {}
            }
            if tag.alone {
                state.close(open.len(), name);
                spaces.truncate(known);
            } else {
                open.push(Open {
                    written: tag.name,
                    name,
                    spaces: known,
                });
            }
        }
    }
    open.is_empty().then_some(state.found)
}

/// Range les valeurs d'un champ. Pour un texte en plusieurs langues : celle par défaut.
fn put(found: &mut Found, which: &str, items: Vec<(bool, String)>) {
    let one = |items: Vec<(bool, String)>| {
        let at = items.iter().position(|i| i.0).unwrap_or(0);
        items.into_iter().nth(at).map(|i| i.1)
    };
    match which {
        "title" => found.title = one(items),
        "description" => found.caption = one(items),
        "rights" => found.rights = one(items),
        "creator" => found.creators = items.into_iter().map(|i| i.1).collect(),
        "subject" => found.keywords = items.into_iter().map(|i| i.1).collect(),
        _ => {}
    }
}

fn resolve<'a>(name: &'a str, spaces: &[(&str, &str)]) -> Name<'a> {
    let (prefix, local) = name.split_once(':').unwrap_or(("", name));
    let space = spaces.iter().rev().find(|s| s.0 == prefix).map(|s| s.1);
    match space {
        Some(RDF) => Name::Rdf(local),
        Some(DC) => Name::Dublin(local),
        _ => Name::Other,
    }
}

struct Tag<'a> {
    name: &'a str,
    attributes: Vec<(&'a str, &'a str)>,
    /// Balise sans contenu.
    alone: bool,
    rest: &'a str,
}

impl<'a> Tag<'a> {
    /// `text` commence juste après « < ».
    fn read(text: &'a str) -> Option<Self> {
        let end = |c: char| c.is_ascii_whitespace() || matches!(c, '/' | '>' | '=' | '<');
        let (name, mut rest) = text.split_at(text.find(end)?);
        let mut attributes = Vec::new();
        if name.is_empty() {
            return None;
        }
        loop {
            rest = rest.trim_ascii_start();
            if let Some(rest) = rest.strip_prefix("/>") {
                return Some(Self {
                    name,
                    attributes,
                    alone: true,
                    rest,
                });
            }
            if let Some(rest) = rest.strip_prefix('>') {
                return Some(Self {
                    name,
                    attributes,
                    alone: false,
                    rest,
                });
            }
            let (key, after) = rest.split_at(rest.find(end)?);
            let after = after.trim_ascii_start().strip_prefix('=')?;
            let after = after.trim_ascii_start();
            let quote = after.chars().next().filter(|c| matches!(c, '"' | '\''))?;
            let (value, after) = after[1..].split_once(quote)?;
            if key.is_empty() || value.contains('<') || attributes.len() >= ATTRIBUTES {
                return None;
            }
            attributes.push((key, value));
            rest = after;
        }
    }
}

/// Seules les cinq entités de base et les caractères numérotés existent.
fn unescape(text: &str, out: &mut String) -> Option<()> {
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let (name, after) = rest[at + 1..].split_once(';')?;
        rest = after;
        let number = |digits: &str, base| {
            let code = u32::from_str_radix(digits, base).ok()?;
            char::from_u32(code)
        };
        out.push(match name {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            _ => match name.strip_prefix("#x") {
                Some(digits) => number(digits, 16)?,
                None => number(name.strip_prefix('#')?, 10)?,
            },
        });
    }
    out.push_str(rest);
    Some(())
}

/// Paquet XMP neuf, avec ces cinq champs, les étoiles, et rien d'autre. `None` : rien à écrire. Si le tout
/// dépasse `max` octets, le texte long est laissé de côté.
pub fn xmp(legend: &Legend, stars: u8, max: usize) -> Option<Vec<u8>> {
    if legend.is_empty() && stars == 0 {
        return None;
    }
    let short = Legend {
        caption: None,
        ..legend.clone()
    };
    let fits = |l: &Legend| Some(packet(l, stars)).filter(|p| p.len() <= max);
    fits(legend)
        .or_else(|| fits(&short).filter(|_| !short.is_empty() || stars > 0))
        .map(String::into_bytes)
}

fn packet(l: &Legend, stars: u8) -> String {
    // Là où les autres logiciels de photo lisent les étoiles.
    let rating = match stars {
        0 => String::new(),
        n => format!(" xmlns:xmp=\"{RATING}\" xmp:Rating=\"{n}\""),
    };
    let safe = |text: &str| {
        let text = text.replace('&', "&amp;").replace('<', "&lt;");
        text.replace('>', "&gt;")
    };
    let list = |name: &str, kind: &str, open: &str, values: &[&str]| {
        if values.is_empty() {
            return String::new();
        }
        let item = |v: &&str| format!("<rdf:li{open}>{}</rdf:li>", safe(v));
        let items: String = values.iter().map(item).collect();
        format!("<dc:{name}><rdf:{kind}>{items}</rdf:{kind}></dc:{name}>\n")
    };
    let alt = |name: &str, value: Option<&str>| {
        list(name, "Alt", " xml:lang=\"x-default\"", value.as_slice())
    };
    let creators: Vec<&str> = l.creators.iter().map(|c| c.0.as_str()).collect();
    let keywords: Vec<&str> = l.keywords.iter().map(|k| k.0.as_str()).collect();
    let fields = [
        alt("title", l.title.as_ref().map(|t| t.0.as_str())),
        alt("description", l.caption.as_ref().map(|t| t.0.as_str())),
        list("creator", "Seq", "", &creators),
        alt("rights", l.rights.as_ref().map(|t| t.0.as_str())),
        list("subject", "Bag", "", &keywords),
    ]
    .concat();
    format!(
        "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n\
         <x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"{RDF}\">\n\
         <rdf:Description rdf:about=\"\" xmlns:dc=\"{DC}\"{rating}>\n{fields}</rdf:Description>\n\
         </rdf:RDF></x:xmpmeta>\n<?xpacket end=\"r\"?>"
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn wrap(inside: &str) -> String {
        format!(
            "<x:xmpmeta xmlns:x='adobe:ns:meta/'><r:RDF xmlns:r='{RDF}'>\
             <r:Description r:about='' xmlns:d='{DC}'>{inside}</r:Description></r:RDF></x:xmpmeta>"
        )
    }

    fn from_xmp(text: &str) -> Legend {
        read(&[], text.as_bytes(), &Exif::default())
    }

    fn set(number: u8, value: &[u8]) -> Vec<u8> {
        let mut out = vec![0x1c, 2, number];
        out.extend((value.len() as u16).to_be_bytes());
        out.extend(value);
        out
    }

    #[test]
    fn what_is_written_is_read_back() {
        let legend = Legend {
            title: Some(DisplayText("Le port & <la mer>".into())),
            caption: Some(NoteText("Première ligne\nseconde \"ligne\"".into())),
            creators: vec![
                DisplayText("Autrice d'essai".into()),
                DisplayText("Autre".into()),
            ],
            rights: Some(DisplayText("© essai".into())),
            keywords: vec![ShortName("mer".into()), ShortName("été".into())],
        };
        let bytes = xmp(&legend, 0, 65_000).unwrap();
        assert_eq!(read(&[], &bytes, &Exif::default()), legend);
        // Trop long : le texte s'en va, le reste passe.
        let short = xmp(&legend, 0, bytes.len() - 1).unwrap();
        assert_eq!(read(&[], &short, &Exif::default()).caption, None);
        assert!(xmp(&legend, 0, 100).is_none());
        assert!(xmp(&Legend::default(), 0, 65_000).is_none());
        // Des étoiles seules suffisent à écrire quelque chose.
        let stars = String::from_utf8(xmp(&Legend::default(), 5, 65_000).unwrap()).unwrap();
        assert!(stars.contains("xmp:Rating=\"5\"") && !stars.contains("dc:title"));
    }

    #[test]
    fn other_ways_of_writing_xmp_are_understood() {
        // Autres préfixes, langue par défaut en second, doublon, CDATA, caractère numéroté.
        let l = from_xmp(&wrap(
            "<d:title><r:Alt><r:li xml:lang='en'>Harbour</r:li>\
             <r:li xml:lang='x-default'>Port &#233;&#x74;&amp;c</r:li></r:Alt></d:title>\
             <d:subject><r:Bag><r:li>mer</r:li><r:li> mer </r:li><r:li/><r:li><![CDATA[a<b]]></r:li>\
             </r:Bag></d:subject><!-- <d:rights>non</d:rights> --><d:creator>Seule</d:creator>",
        ));
        assert_eq!(l.title.unwrap().0, "Port ét&c");
        let words: Vec<_> = l.keywords.iter().map(|k| k.0.as_str()).collect();
        assert_eq!(words, ["mer", "a<b"]);
        assert_eq!(l.creators[0].0, "Seule");
        assert_eq!(l.rights, None);
        let short = format!(
            "<r:RDF xmlns:r='{RDF}' xmlns:d='{DC}'><r:Description d:rights='Tous droits'/></r:RDF>"
        );
        assert_eq!(from_xmp(&short).rights.unwrap().0, "Tous droits");
    }

    #[test]
    fn trapped_xml_gives_nothing_and_stops() {
        let good = "<d:title>vu</d:title>";
        assert!(!from_xmp(&wrap(good)).is_empty());
        let deep = format!("{}{}", "<a>".repeat(5000), "</a>".repeat(5000));
        let wide = "<a/>".repeat(NODES + 1);
        let spaces: String = (0..100).map(|i| format!(" xmlns:p{i}='x'")).collect();
        for bad in [
            format!(
                "<!DOCTYPE a [<!ENTITY e 'eeee'><!ENTITY f '&e;&e;'>]>{}",
                wrap(good)
            ),
            format!("<!DOCTYPE a SYSTEM 'file:///c:/secret.txt'>{}", wrap(good)),
            wrap(&format!("{good}<d:rights>&f;</d:rights>")),
            wrap(&format!("{good}<d:rights>&#xD800;</d:rights>")),
            wrap(&format!("{good}{deep}")),
            wrap(&format!("{good}{wide}")),
            wrap(&format!("{good}<a{spaces}/>")),
            wrap(&format!("{good}<a></b>")),
            wrap(&format!("{good}<a b='<'/>")),
            wrap(&format!("{good}<!-- sans fin")),
            wrap(good).replace("</x:xmpmeta>", ""),
            format!("{}{}", wrap(good), " ".repeat(MAX_BLOCK)),
        ] {
            assert!(from_xmp(&bad).is_empty(), "{}", &bad[..60]);
        }
        // Un nom semblable dans un autre vocabulaire ne compte pas.
        let other = wrap(good).replace(DC, "http://example.org/");
        assert!(from_xmp(&other).is_empty());
        let mut bytes = wrap(good).into_bytes();
        bytes.push(0xff);
        assert!(read(&[], &bytes, &Exif::default()).is_empty());
    }

    #[test]
    fn iptc_is_read_in_utf8_or_in_windows_1252() {
        let mut b = [
            set(5, b"\xc9t\xe9 \x96 2024"),
            set(25, b"mer"),
            set(25, b"port"),
        ]
        .concat();
        b.extend(set(120, b"Une\rdeux"));
        let l = read(&b, &[], &Exif::default());
        assert_eq!(l.title.unwrap().0, "Été – 2024");
        assert_eq!(l.caption.unwrap().0, "Une\ndeux");
        assert_eq!(l.keywords.len(), 2);
        // Marqué UTF-8, et rangé dans un bloc de Photoshop après un autre.
        let mut inside = b"\x1c\x01\x5a\0\x03\x1b%G".to_vec();
        inside.extend(set(116, "© essai".as_bytes()));
        let mut blocks = b"8BIM\x03\xed\x03abc\0\0\0\x03xyz\0".to_vec();
        blocks.extend(b"8BIM\x04\x04\0\0");
        blocks.extend((inside.len() as u32).to_be_bytes());
        blocks.extend(&inside);
        let l = read(&blocks, &[], &Exif::default());
        assert_eq!(l.rights.unwrap().0, "© essai");
        // Le XMP passe avant.
        let l = read(
            &b,
            wrap("<d:title>neuf</d:title>").as_bytes(),
            &Exif::default(),
        );
        assert_eq!(l.title.unwrap().0, "neuf");
        assert_eq!(l.keywords.len(), 2);
    }

    #[test]
    fn lying_lengths_are_survived() {
        let whole = [set(5, b"titre"), set(25, b"mot")].concat();
        for cut in 0..whole.len() {
            read(&whole[..cut], &[], &Exif::default());
        }
        for lie in [
            &b"\x1c\x02\x05\xff\xff\0"[..],
            b"\x1c\x02\x05\x80\x04\xff\xff\xff\xffx",
            b"\x1c\x02\x05\x80\x08\0\0\0\0\0\0\0\x01x",
            b"8BIM\x04\x04\0\0\xff\xff\xff\xffxx",
            b"8BIM\x04\x04\xff",
            b"8BIM",
        ] {
            assert!(read(lie, &[], &Exif::default()).is_empty());
        }
        let many: Vec<u8> = (0..9000)
            .flat_map(|i| set(25, format!("m{i}").as_bytes()))
            .collect();
        assert_eq!(read(&many, &[], &Exif::default()).keywords.len(), KEYWORDS);
        let long = "é ".repeat(3000);
        let l = read(&set(25, long.as_bytes()), &[], &Exif::default());
        assert!(l.keywords[0].0.chars().count() <= WORD && !l.keywords[0].0.ends_with(' '));
        // Marques qui retournent le texte à l'écran.
        let l = from_xmp(&wrap("<d:title>a\u{202e}b\u{feff}\u{7}</d:title>"));
        assert_eq!(l.title.unwrap().0, "ab");
    }
}
