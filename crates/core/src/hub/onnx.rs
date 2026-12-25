//! Lecture stricte d'un fichier ONNX, sans l'exécuter ni le charger : ce qu'il demande, ce qu'il
//! rend, et de quoi il est fait. Seul le moteur isolé l'ouvrira ensuite pour de bon.
//!
//! Un fichier ONNX est un message « protobuf » : des champs numérotés, l'un dans l'autre. Les
//! poids sont sautés, jamais lus en mémoire.

use std::io::{BufReader, Read, Seek, SeekFrom};

const DAMAGED: &str = "models.not_onnx";
const OPERATOR: &str = "models.operator_unknown";
const SHAPE: &str = "models.shape_unknown";
const VERSION: &str = "models.version_unknown";
const EXTERNAL: &str = "models.external_data";

/// Versions du vocabulaire ONNX que nos moteurs savent lire.
const VERSIONS: std::ops::RangeInclusive<u64> = 7..=20;
const MAX_NODES: u32 = 200_000;
const MAX_NAMES: usize = 100_000;
/// Graphes l'un dans l'autre (`If`).
const MAX_DEPTH: u32 = 4;

/// Opérateurs acceptés, tous du vocabulaire standard : calcul sur des tableaux de nombres. Ni
/// boucle sans fin possible, ni hasard, ni texte, ni opérateur d'un éditeur particulier.
const OPERATORS: &str = "Abs Add And ArgMax ArgMin AveragePool BatchNormalization Cast CastLike \
    Ceil Celu Clip Concat Constant ConstantOfShape Conv ConvInteger ConvTranspose Cos \
    CumSum DepthToSpace DequantizeLinear Div DynamicQuantizeLinear Einsum Elu Equal Erf Exp \
    Expand Flatten Floor Gather GatherElements GatherND Gelu Gemm GlobalAveragePool \
    GlobalMaxPool Greater GreaterOrEqual GridSample GroupNormalization HardSigmoid HardSwish \
    Identity If InstanceNormalization LRN LayerNormalization LeakyRelu Less LessOrEqual Log \
    LogSoftmax MatMul MatMulInteger Max MaxPool Mean Min Mish Mod Mul Neg Not OneHot Or PRelu \
    Pad Pow QLinearConv QLinearMatMul QuantizeLinear Range Reciprocal ReduceL1 ReduceL2 \
    ReduceLogSum ReduceLogSumExp ReduceMax ReduceMean ReduceMin ReduceProd ReduceSum \
    ReduceSumSquare Relu Reshape Resize Round ScatterElements ScatterND Selu Shape Sigmoid Sign \
    Sin Size Slice Softmax Softplus Softsign SpaceToDepth Split Sqrt Squeeze Sub Sum Tan Tanh \
    ThresholdedRelu Tile TopK Transpose Trilu Unsqueeze Upsample Where Xor";

type Checked<T> = Result<T, &'static str>;

/// Ce qu'un modèle d'image demande.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sheet {
    /// Côté de la seule image acceptée ; rien si la taille est libre.
    pub side: Option<u32>,
}

/// Un champ : son numéro, et sa valeur ou la fin de son contenu.
enum Field {
    Number(u32, u64),
    Inside(u32, u64),
    Skipped,
}

struct Scan<R> {
    file: BufReader<R>,
    at: u64,
    nodes: u32,
}

/// Une dimension : fixe, ou libre.
type Side = Option<u64>;

struct Value {
    name: String,
    /// Nombres à virgule de 32 bits.
    floats: bool,
    sides: Vec<Side>,
}

impl<R: Read + Seek> Scan<R> {
    fn number(&mut self) -> Checked<u64> {
        let mut value = 0u64;
        for shift in 0..10 {
            let mut byte = [0];
            self.file.read_exact(&mut byte).map_err(|_| DAMAGED)?;
            self.at += 1;
            value |= u64::from(byte[0] & 0x7f)
                .checked_shl(shift * 7)
                .unwrap_or(0);
            if byte[0] < 0x80 {
                return Ok(value);
            }
        }
        Err(DAMAGED)
    }

    fn skip(&mut self, to: u64) -> Checked<()> {
        let step = i64::try_from(to.checked_sub(self.at).ok_or(DAMAGED)?).map_err(|_| DAMAGED)?;
        self.file.seek_relative(step).map_err(|_| DAMAGED)?;
        self.at = to;
        Ok(())
    }

    /// Champ suivant de ce message, ou rien à sa fin.
    fn field(&mut self, end: u64) -> Checked<Option<Field>> {
        if self.at == end {
            return Ok(None);
        }
        let key = self.number()?;
        let name = u32::try_from(key >> 3).map_err(|_| DAMAGED)?;
        let field = match key & 7 {
            0 => Field::Number(name, self.number()?),
            2 => {
                let size = self.number()?;
                let stop = self.at.checked_add(size).filter(|s| *s <= end);
                Field::Inside(name, stop.ok_or(DAMAGED)?)
            }
            kind @ (1 | 5) => {
                self.skip(self.at + if kind == 1 { 8 } else { 4 })?;
                Field::Skipped
            }
            _ => return Err(DAMAGED),
        };
        if self.at > end || name == 0 {
            return Err(DAMAGED);
        }
        Ok(Some(field))
    }

    fn text(&mut self, end: u64) -> Checked<String> {
        let size = usize::try_from(end - self.at).map_err(|_| DAMAGED)?;
        if size > 4096 {
            return Err(DAMAGED);
        }
        let mut bytes = vec![0; size];
        self.file.read_exact(&mut bytes).map_err(|_| DAMAGED)?;
        self.at = end;
        String::from_utf8(bytes).map_err(|_| DAMAGED)
    }

    /// Un tableau de poids : son nom. Ses nombres doivent être dans le fichier lui-même.
    fn tensor(&mut self, end: u64) -> Checked<String> {
        let mut name = String::new();
        while let Some(field) = self.field(end)? {
            match field {
                Field::Inside(8, stop) => name = self.text(stop)?,
                Field::Inside(13, _) => return Err(EXTERNAL),
                Field::Number(14, place) if place != 0 => return Err(EXTERNAL),
                Field::Inside(_, stop) => self.skip(stop)?,
                _ => {}
            }
        }
        Ok(name)
    }

    fn sparse(&mut self, end: u64) -> Checked<()> {
        while let Some(field) = self.field(end)? {
            match field {
                Field::Inside(1 | 2, stop) => drop(self.tensor(stop)?),
                Field::Inside(_, stop) => self.skip(stop)?,
                _ => {}
            }
        }
        Ok(())
    }

    fn attribute(&mut self, end: u64, depth: u32) -> Checked<()> {
        while let Some(field) = self.field(end)? {
            match field {
                Field::Inside(5 | 10, stop) => drop(self.tensor(stop)?),
                Field::Inside(6 | 11, stop) => drop(self.graph(stop, depth + 1)?),
                Field::Inside(22 | 23, stop) => self.sparse(stop)?,
                Field::Inside(_, stop) => self.skip(stop)?,
                _ => {}
            }
        }
        Ok(())
    }

    fn node(&mut self, end: u64, depth: u32) -> Checked<()> {
        self.nodes += 1;
        if self.nodes > MAX_NODES {
            return Err(DAMAGED);
        }
        let (mut kind, mut domain) = (String::new(), String::new());
        while let Some(field) = self.field(end)? {
            match field {
                Field::Inside(4, stop) => kind = self.text(stop)?,
                Field::Inside(7, stop) => domain = self.text(stop)?,
                Field::Inside(5, stop) => self.attribute(stop, depth)?,
                Field::Inside(_, stop) => self.skip(stop)?,
                _ => {}
            }
        }
        let standard = domain.is_empty() || domain == "ai.onnx";
        if standard && OPERATORS.split_ascii_whitespace().any(|o| o == kind) {
            Ok(())
        } else {
            Err(OPERATOR)
        }
    }

    /// Nom, type et taille d'une entrée ou d'une sortie.
    fn value(&mut self, end: u64) -> Checked<Value> {
        let mut value = Value {
            name: String::new(),
            floats: false,
            sides: Vec::new(),
        };
        while let Some(field) = self.field(end)? {
            match field {
                Field::Inside(1, stop) => value.name = self.text(stop)?,
                Field::Inside(2, stop) => self.kind(stop, &mut value)?,
                Field::Inside(_, stop) => self.skip(stop)?,
                _ => {}
            }
        }
        Ok(value)
    }

    fn kind(&mut self, end: u64, value: &mut Value) -> Checked<()> {
        while let Some(field) = self.field(end)? {
            let tensor = match field {
                Field::Inside(1, stop) => stop,
                // Un simple commentaire.
                Field::Inside(6, stop) => {
                    self.skip(stop)?;
                    continue;
                }
                // Une liste, un dictionnaire : pas une image.
                _ => return Err(SHAPE),
            };
            while let Some(field) = self.field(tensor)? {
                match field {
                    Field::Number(1, kind) => value.floats = kind == 1,
                    Field::Inside(2, stop) => self.sides(stop, &mut value.sides)?,
                    Field::Inside(_, stop) => self.skip(stop)?,
                    _ => {}
                }
            }
        }
        Ok(())
    }

    fn sides(&mut self, end: u64, sides: &mut Vec<Side>) -> Checked<()> {
        while let Some(field) = self.field(end)? {
            let Field::Inside(1, stop) = field else {
                return Err(DAMAGED);
            };
            let mut side = None;
            while let Some(field) = self.field(stop)? {
                match field {
                    // Certains outils écrivent 0 ou -1 pour une taille libre.
                    Field::Number(1, n) => side = Some(n).filter(|n| *n > 0 && *n >> 32 == 0),
                    Field::Inside(_, stop) => self.skip(stop)?,
                    _ => {}
                }
            }
            sides.push(side);
            if sides.len() > 8 {
                return Err(SHAPE);
            }
        }
        Ok(())
    }

    /// Entrées et sorties d'un graphe ; les poids qu'il contient ne sont pas des entrées.
    fn graph(&mut self, end: u64, depth: u32) -> Checked<[Vec<Value>; 2]> {
        if depth > MAX_DEPTH {
            return Err(DAMAGED);
        }
        let (mut inputs, mut outputs) = (Vec::new(), Vec::new());
        let mut weights = std::collections::HashSet::new();
        while let Some(field) = self.field(end)? {
            match field {
                Field::Inside(1, stop) => self.node(stop, depth)?,
                Field::Inside(5, stop) => {
                    weights.insert(self.tensor(stop)?);
                }
                Field::Inside(15, stop) => self.sparse(stop)?,
                Field::Inside(11, stop) => inputs.push(self.value(stop)?),
                Field::Inside(12, stop) => outputs.push(self.value(stop)?),
                Field::Inside(_, stop) => self.skip(stop)?,
                _ => {}
            }
            if inputs.len().max(outputs.len()).max(weights.len()) > MAX_NAMES {
                return Err(DAMAGED);
            }
        }
        inputs.retain(|v| !weights.contains(&v.name));
        Ok([inputs, outputs])
    }
}

/// Une image en couleurs seule : `[1, 3, hauteur, largeur]`, en nombres à virgule.
fn picture(values: &[Value]) -> Checked<[Side; 2]> {
    let [value] = values else { return Err(SHAPE) };
    let fits = |side: Side, wanted: u64| side.is_none_or(|n| n == wanted);
    match value.sides[..] {
        [one, colours, height, width] if value.floats && fits(one, 1) && fits(colours, 3) => {
            Ok([height, width])
        }
        _ => Err(SHAPE),
    }
}

/// Contrôle tout le fichier. L'erreur est la clé du texte qui l'explique.
pub fn read<R: Read + Seek>(mut file: R) -> Checked<Sheet> {
    let end = file.seek(SeekFrom::End(0)).map_err(|_| DAMAGED)?;
    file.rewind().map_err(|_| DAMAGED)?;
    let mut scan = Scan {
        file: BufReader::with_capacity(64 << 10, file),
        at: 0,
        nodes: 0,
    };
    let (mut graph, mut version) = (None, None);
    while let Some(field) = scan.field(end)? {
        match field {
            Field::Inside(7, stop) => {
                if graph.replace(scan.graph(stop, 0)?).is_some() {
                    return Err(DAMAGED);
                }
            }
            Field::Inside(8, stop) => {
                let (mut domain, mut number) = (String::new(), 0);
                while let Some(field) = scan.field(stop)? {
                    match field {
                        Field::Inside(1, stop) => domain = scan.text(stop)?,
                        Field::Number(2, n) => number = n,
                        Field::Inside(_, stop) => scan.skip(stop)?,
                        _ => {}
                    }
                }
                if domain.is_empty() || domain == "ai.onnx" {
                    version = Some(number);
                }
            }
            // Réglages d'entraînement et fonctions maison : pas pour un modèle prêt à servir.
            Field::Inside(20 | 25, _) => return Err(OPERATOR),
            Field::Inside(_, stop) => scan.skip(stop)?,
            _ => {}
        }
    }
    let [inputs, outputs] = graph.ok_or(DAMAGED)?;
    if !version.is_some_and(|v| VERSIONS.contains(&v)) {
        return Err(VERSION);
    }
    picture(&outputs)?;
    let side = match picture(&inputs)? {
        [None, None] => None,
        // Une taille imposée doit être carrée, et tenir dans une tuile.
        [Some(h), Some(w)] if h == w && (64..=1024).contains(&h) => Some(h as u32),
        _ => return Err(SHAPE),
    };
    Ok(Sheet { side })
}

#[cfg(test)]
#[path = "../../tests/common/onnx.rs"]
#[allow(dead_code)]
mod made;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::io::Cursor;

    use super::made::*;
    use super::*;

    fn seen(bytes: Vec<u8>) -> Checked<Sheet> {
        read(Cursor::new(bytes))
    }

    #[test]
    fn an_ordinary_picture_model_is_understood() {
        assert_eq!(seen(same(0)), Ok(Sheet { side: None }));
        assert_eq!(seen(twice()), Ok(Sheet { side: None }));
        let fixed = model(
            17,
            &[node("Relu", "x", "y")],
            &[],
            [Some(256); 2],
            [None; 2],
        );
        assert_eq!(seen(fixed), Ok(Sheet { side: Some(256) }));
    }

    #[test]
    fn anything_else_is_refused() {
        let relu = || node("Relu", "x", "y");
        let free = [None; 2];
        let with = |n: Vec<u8>| model(17, &[n], &[], free, free);
        // Un graphe caché dans un attribut est regardé comme les autres.
        let hidden = |inner: Vec<u8>| {
            let attribute = [field(1, b"then_branch"), field(6, &field(1, &inner))].concat();
            with([node("If", "x", "y"), field(5, &attribute)].concat())
        };
        assert!(seen(hidden(relu())).is_ok());
        let outside = [number(1, 1), number(2, 1), number(14, 1), field(8, b"w")].concat();
        let place = [field(1, b"location"), field(2, b"C:/Windows/win.ini")].concat();
        let named = [
            number(1, 1),
            number(2, 1),
            field(13, &place),
            field(8, b"w"),
        ]
        .concat();
        let huge = vec![0x3a, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x7f];
        let cut = twice();
        for (bytes, why) in [
            (Vec::new(), DAMAGED),
            (b"\x80\x04\x95\x10\x00\x00\x00".to_vec(), DAMAGED),
            (b"<!DOCTYPE html><html></html>".to_vec(), DAMAGED),
            (huge, DAMAGED),
            (cut[..cut.len() - 9].to_vec(), DAMAGED),
            (with(node("Loop", "x", "y")), OPERATOR),
            (with(node("RandomNormal", "x", "y")), OPERATOR),
            (with(node("relu", "x", "y")), OPERATOR),
            (with([relu(), field(7, b"com.example")].concat()), OPERATOR),
            (hidden(node("PythonOp", "x", "y")), OPERATOR),
            ([with(relu()), field(25, b"")].concat(), OPERATOR),
            ([with(relu()), field(20, b"")].concat(), OPERATOR),
            (model(17, &[relu()], &[outside], free, free), EXTERNAL),
            (model(17, &[relu()], &[named], free, free), EXTERNAL),
            (model(6, &[relu()], &[], free, free), VERSION),
            (model(99, &[relu()], &[], free, free), VERSION),
            (
                model(17, &[relu()], &[], [Some(256), Some(128)], free),
                SHAPE,
            ),
            (model(17, &[relu()], &[], [Some(256), None], free), SHAPE),
            (model(17, &[relu()], &[], [Some(8), Some(8)], free), SHAPE),
            (
                model(17, &[relu()], &[], [Some(4096), Some(4096)], free),
                SHAPE,
            ),
        ] {
            assert_eq!(seen(bytes), Err(why));
        }
    }

    #[test]
    fn no_damage_makes_the_reader_fall() {
        let good = twice();
        let mut seed = 7u32;
        for _ in 0..20_000 {
            let mut bad = good.clone();
            for _ in 0..3 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let at = (seed >> 8) as usize % bad.len();
                bad[at] = (seed >> 3) as u8;
            }
            let _ = seen(bad);
        }
    }
}
