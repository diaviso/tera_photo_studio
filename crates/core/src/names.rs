//! Noms de fichiers valables sous Windows.

use std::io::{self, ErrorKind};
use std::path::Path;

use tp_platform::files::publish;
use tp_protocol::common::{DisplayText, PixelSize, is_reserved_windows_name};

/// Longueur du nom sans extension : laisse la place d'un numéro et du nom provisoire.
const MAX_STEM: usize = 150;

/// Nom affichable d'un fichier existant.
pub fn display(name: &str) -> DisplayText {
    let clean: String = name.chars().filter(|c| !c.is_control()).take(400).collect();
    DisplayText(if clean.is_empty() { "?".into() } else { clean })
}

/// Remplace ce que Windows refuse, sans jamais produire un nom vide ou réservé.
pub fn clean(stem: &str) -> String {
    let safe = |c: char| {
        if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
            '_'
        } else {
            c
        }
    };
    let mut out: String = stem.chars().map(safe).take(MAX_STEM).collect();
    out.truncate(out.trim_end_matches([' ', '.']).len());
    let out = out.trim_start().to_owned();
    if out.is_empty() || is_reserved_windows_name(&out) {
        format!("photo {out}").trim_end().to_owned()
    } else {
        out
    }
}

pub fn stem(file_name: &str) -> &str {
    match file_name.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => file_name,
    }
}

/// Applique un modèle de nom. `index` commence à 1.
pub fn from_template(template: &str, source: &str, size: PixelSize, index: usize) -> String {
    let name = template
        .replace("{width}", &size.width.to_string())
        .replace("{height}", &size.height.to_string())
        .replace("{index}", &format!("{index:03}"))
        .replace("{preset}", "")
        // En dernier : un nom de photo peut contenir une accolade.
        .replace("{stem}", stem(source));
    clean(&name)
}

/// `photo.jpg`, puis `photo (2).jpg`, `photo (3).jpg`…
pub fn numbered(stem: &str, extension: &str, n: u32) -> String {
    match n {
        0 | 1 => format!("{stem}.{extension}"),
        _ => format!("{stem} ({n}).{extension}"),
    }
}

/// Donne à un fichier provisoire le premier nom libre. Rien n'est remplacé.
pub fn publish_free(
    draft: &Path,
    folder: &Path,
    stem: &str,
    extension: &str,
) -> io::Result<String> {
    for n in 1..1000 {
        let name = numbered(stem, extension, n);
        match publish(draft, &folder.join(&name)) {
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            done => return done.map(|()| name),
        }
    }
    Err(ErrorKind::AlreadyExists.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_windows_accepts() {
        let size = PixelSize {
            width: 40,
            height: 30,
        };
        let name = |t: &str, s: &str| from_template(t, s, size, 7);
        assert_eq!(
            name("{stem} {width}x{height}", "Été à Dakar.JPG"),
            "Été à Dakar 40x30"
        );
        assert_eq!(name("{index}-{stem}", "a.b.png"), "007-a.b");
        assert_eq!(name("{stem}", "{width}.jpg"), "{width}");
        assert_eq!(name("{stem}", "CON.jpg"), "photo CON");
        assert_eq!(name("{stem}", "COM1.old.jpg"), "photo COM1.old");
        assert_eq!(name("{stem}. ", "x.jpg"), "x");
        assert_eq!(name(" ", "x.jpg"), "photo");
        assert_eq!(name("{stem}", ".jpg"), ".jpg");
        assert_eq!(name("{stem}", &"é".repeat(300)).chars().count(), MAX_STEM);
        assert_eq!(numbered("a", "png", 1), "a.png");
        assert_eq!(numbered("a", "png", 3), "a (3).png");
        assert_eq!(display("a\u{7}b").0, "ab");
    }
}
