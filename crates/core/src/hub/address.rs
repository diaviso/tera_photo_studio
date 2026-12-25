//! Adresses que l'application accepte de contacter pour un modèle.

/// Sites où un téléchargement peut commencer. En ajouter un demande une nouvelle version.
const STARTS: [&str; 1] = ["huggingface.co"];
/// Domaine des serveurs de fichiers de ce site : il y renvoie chaque demande.
const STORES: &str = ".hf.co";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Address {
    pub host: String,
    /// Chemin et question, tels qu'envoyés au serveur.
    pub target: String,
}

impl Address {
    /// Adresse HTTPS complète, sans identifiant, sans port et sans adresse chiffrée en nombres.
    pub fn parse(url: &str) -> Option<Self> {
        let rest = url.strip_prefix("https://")?;
        let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let (host, rest) = rest.split_at(end);
        let host = host.to_ascii_lowercase();
        let label = |l: &str| {
            let plain = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-';
            !l.is_empty() && !l.starts_with('-') && !l.ends_with('-') && l.bytes().all(plain)
        };
        let named = host
            .rsplit('.')
            .next()?
            .bytes()
            .all(|b| b.is_ascii_lowercase());
        if !named || !host.contains('.') || !host.split('.').all(label) {
            return None;
        }
        let target = rest.split('#').next().unwrap_or_default();
        let target = if target.starts_with('/') {
            target.to_owned()
        } else {
            format!("/{target}")
        };
        let plain = target.len() < 8000 && target.bytes().all(|b| (0x21..0x7f).contains(&b));
        plain.then_some(Self { host, target })
    }

    /// Un téléchargement peut commencer ici.
    pub fn may_start(&self) -> bool {
        STARTS.contains(&self.host.as_str())
    }

    /// Où ce serveur renvoie, si l'application accepte d'y aller.
    pub fn follow(&self, location: &str) -> Option<Self> {
        let next = if location.starts_with('/') && !location.starts_with("//") {
            Self::parse(&format!("https://{}{location}", self.host))?
        } else {
            Self::parse(location)?
        };
        (next.may_start() || next.host.ends_with(STORES)).then_some(next)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn only_our_sites_are_contacted() {
        let start = Address::parse("https://HuggingFace.co/a/b.onnx?x=1#fin").unwrap();
        assert!(start.may_start());
        assert_eq!(start.target, "/a/b.onnx?x=1");
        assert_eq!(start.follow("/ailleurs").unwrap().target, "/ailleurs");
        let store = start
            .follow("https://us.aws.cdn.hf.co/f?sig=a%2Fb")
            .unwrap();
        assert!(!store.may_start());
        for bad in [
            "http://huggingface.co/a",
            "https://huggingface.co.example.com/a",
            "https://hf.co.example.com/a",
            "https://nothf.co/a",
            "https://huggingface.co@example.com/a",
            "https://huggingface.co:8443/a",
            "https://127.0.0.1/a",
            "https://[::1]/a",
            "https://localhost/a",
            "https://2130706433/a",
            "//example.com/a",
            "file:///C:/Windows/win.ini",
            "https://us.aws.cdn.hf.co/a b",
            "https://us.aws.cdn.hf.co/a\r\nX: y",
            "",
        ] {
            assert_eq!(start.follow(bad), None, "{bad}");
        }
    }
}
