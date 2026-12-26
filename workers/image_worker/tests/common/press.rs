//! Fichiers d'essai fabriqués par calcul : le profil d'une presse imaginaire, et des images à
//! quatre encres. Aucun profil réel, d'aucune marque.
#![allow(dead_code, clippy::unwrap_used)]

/// sRGB linéaire vers XYZ sous D50, et retour.
const TO_XYZ: [[f64; 3]; 3] = [
    [0.436_074_7, 0.385_064_9, 0.143_080_4],
    [0.222_504_5, 0.716_878_6, 0.060_616_9],
    [0.013_932_2, 0.097_104_5, 0.714_173_3],
];
const FROM_XYZ: [[f64; 3]; 3] = [
    [3.133_856_4, -1.616_866_8, -0.490_614_8],
    [-0.978_768_6, 1.916_141_6, 0.033_454_1],
    [0.071_945_2, -0.228_991_3, 1.405_242_7],
];
const WHITE: [f64; 3] = [0.9642, 1.0, 0.8249];
const EPSILON: f64 = 216.0 / 24389.0;
const KAPPA: f64 = 24389.0 / 27.0;

fn turn(m: &[[f64; 3]; 3], c: [f64; 3]) -> [f64; 3] {
    m.map(|m| m[0] * c[0] + m[1] * c[1] + m[2] * c[2])
}

fn lab(rgb: [f64; 3]) -> [f64; 3] {
    let xyz = turn(&TO_XYZ, rgb);
    let f: [f64; 3] = std::array::from_fn(|i| {
        let v = xyz[i] / WHITE[i];
        if v > EPSILON {
            v.cbrt()
        } else {
            (KAPPA * v + 16.0) / 116.0
        }
    });
    [
        116.0 * f[1] - 16.0,
        500.0 * (f[0] - f[1]),
        200.0 * (f[1] - f[2]),
    ]
}

fn unlab([l, a, b]: [f64; 3]) -> [f64; 3] {
    let y = (l + 16.0) / 116.0;
    let f = [y + a / 500.0, y, y - b / 200.0];
    let xyz = std::array::from_fn(|i| {
        let cube = f[i] * f[i] * f[i];
        let v = if cube > EPSILON {
            cube
        } else {
            (116.0 * f[i] - 16.0) / KAPPA
        };
        v * WHITE[i]
    });
    turn(&FROM_XYZ, xyz)
}

/// Lumière que renvoie le papier sous ces encres, chacune de 0 à 1, en sRGB linéaire.
pub fn paper(ink: [f64; 4]) -> [f64; 3] {
    let bare: f64 = ink.iter().map(|v| 1.0 - v).product();
    let light = |v: f64| 0.8 * (1.0 - v) * (1.0 - ink[3]) + 0.2 * bare;
    [light(ink[0]), light(ink[1]), light(ink[2])]
}

fn whole(v: f64) -> [u8; 2] {
    (v.round().clamp(0.0, 65535.0) as u16).to_be_bytes()
}

/// Table `lut16Type` : entrées et sorties droites, matrice identité.
fn table(inputs: u8, outputs: u8, grid: u8, values: Vec<u8>) -> Vec<u8> {
    let mut b = b"mft2\0\0\0\0".to_vec();
    b.extend([inputs, outputs, grid, 0]);
    for i in 0..9 {
        let one: u32 = if i % 4 == 0 { 65536 } else { 0 };
        b.extend(one.to_be_bytes());
    }
    b.extend([0, 2, 0, 2]);
    b.extend([0u8, 0, 255, 255].repeat(inputs.into()));
    b.extend(values);
    b.extend([0u8, 0, 255, 255].repeat(outputs.into()));
    b
}

/// Profil ICC de version 2 rangé dans l'espace Lab.
pub fn icc(class: &[u8; 4], space: &[u8; 4], mut tags: Vec<(&[u8; 4], Vec<u8>)>) -> Vec<u8> {
    let mut name = b"desc\0\0\0\0\0\0\0\x0fPapier d'essai\0".to_vec();
    name.extend([0; 78]);
    let mut white = b"XYZ \0\0\0\0".to_vec();
    for v in WHITE {
        white.extend(((v * 65536.0) as u32).to_be_bytes());
    }
    tags.push((b"desc", name));
    tags.push((b"wtpt", white.clone()));
    tags.push((b"cprt", b"text\0\0\0\0Essai\0".to_vec()));
    let start = 132 + 12 * tags.len();
    let (mut list, mut data): (Vec<u8>, Vec<u8>) = (Vec::new(), Vec::new());
    for (tag, mut value) in tags {
        value.resize(value.len().next_multiple_of(4), 0);
        list.extend(tag);
        list.extend(((start + data.len()) as u32).to_be_bytes());
        list.extend((value.len() as u32).to_be_bytes());
        data.extend(value);
    }
    let mut b = vec![0u8; 128];
    b[..4].copy_from_slice(&((start + data.len()) as u32).to_be_bytes());
    b[8..10].copy_from_slice(&[2, 0x40]);
    b[12..16].copy_from_slice(class);
    b[16..20].copy_from_slice(space);
    b[20..24].copy_from_slice(b"Lab ");
    b[36..40].copy_from_slice(b"acsp");
    b[68..80].copy_from_slice(&white[8..20]);
    b.extend(((list.len() / 12) as u32).to_be_bytes());
    b.extend(list);
    b.extend(data);
    b
}

/// Profil de la presse imaginaire décrite par [`paper`].
pub fn press() -> Vec<u8> {
    const INKS: usize = 9;
    const LAB: usize = 17;
    let step = |i: usize, n: usize| i as f64 / (n - 1) as f64;
    let mut there = Vec::new();
    for i in 0..INKS.pow(4) {
        let digit = |k: u32| step(i / INKS.pow(k) % INKS, INKS);
        let [l, a, b] = lab(paper([digit(3), digit(2), digit(1), digit(0)]));
        there.extend(whole(l * 652.8));
        there.extend(whole((a + 128.0) * 256.0));
        there.extend(whole((b + 128.0) * 256.0));
    }
    let mut back = Vec::new();
    for i in 0..LAB.pow(3) {
        let digit = |k: u32| step(i / LAB.pow(k) % LAB, LAB) * 65535.0;
        let place = [
            digit(2) / 652.8,
            digit(1) / 256.0 - 128.0,
            digit(0) / 256.0 - 128.0,
        ];
        for v in unlab(place) {
            back.extend(whole((1.0 - (v / 0.8).clamp(0.0, 1.0)) * 65535.0));
        }
        back.extend([0, 0]);
    }
    let tables = vec![
        (b"A2B0", table(4, 3, INKS as u8, there)),
        (b"B2A0", table(3, 4, LAB as u8, back)),
    ];
    icc(b"prtr", b"CMYK", tables)
}

/// JPEG de 16 sur 16 à quatre composantes : quatre carrés unis, avec les valeurs du fichier.
/// `adobe` : la transformation annoncée par le marqueur, 0 pour CMJN, 2 pour YCCK.
pub fn jpeg(squares: [[u8; 4]; 4], profile: Option<&[u8]>, adobe: Option<u8>) -> Vec<u8> {
    let mut b = vec![0xff, 0xd8];
    let mut part = |kind: u8, body: &[u8]| {
        b.extend([0xff, kind]);
        b.extend(((body.len() + 2) as u16).to_be_bytes());
        b.extend(body);
    };
    if let Some(transform) = adobe {
        part(
            0xee,
            &[b"Adobe\0\x64\0\0\0\0".as_slice(), &[transform]].concat(),
        );
    }
    let pieces: Vec<&[u8]> = profile.map_or(Vec::new(), |p| p.chunks(60_000).collect());
    for (i, piece) in pieces.iter().enumerate() {
        let head = [i as u8 + 1, pieces.len() as u8];
        part(0xe2, &[b"ICC_PROFILE\0".as_slice(), &head, *piece].concat());
    }
    let four = |f: fn(u8) -> Vec<u8>| (1..=4u8).flat_map(f).collect::<Vec<u8>>();
    part(0xdb, &[&[0u8][..], &[8; 64]].concat());
    let planes = four(|i| vec![i, 0x11, 0]);
    part(0xc0, &[&[8u8, 0, 16, 0, 16, 4][..], &planes].concat());
    let digits: Vec<u8> = (0..12).collect();
    let mut lengths = [0u8; 17];
    lengths[4] = 12;
    part(0xc4, &[&lengths[..], &digits].concat());
    let mut lengths = [0u8; 18];
    (lengths[0], lengths[1]) = (0x10, 1);
    part(0xc4, &lengths);
    let scans = four(|i| vec![i, 0]);
    part(0xda, &[&[4u8][..], &scans, &[0, 63, 0]].concat());
    // Un seul coefficient par carré : sa valeur moyenne, écrite en écart avec le précédent.
    let (mut bits, mut last) = (String::new(), [0i32; 4]);
    for square in squares {
        for (value, last) in square.into_iter().zip(&mut last) {
            let value = i32::from(value) - 128;
            let step = value - std::mem::replace(last, value);
            let size = 32 - step.unsigned_abs().leading_zeros();
            bits.push_str(&format!("{size:04b}"));
            if size > 0 {
                let code = if step > 0 {
                    step
                } else {
                    step + (1 << size) - 1
                };
                bits.push_str(&format!("{code:0width$b}", width = size as usize));
            }
            // Fin du bloc : aucun détail.
            bits.push('0');
        }
    }
    while bits.len() % 8 > 0 {
        bits.push('1');
    }
    for eight in bits.as_bytes().chunks(8) {
        let byte = eight.iter().fold(0u8, |v, b| (v << 1) | (b - b'0'));
        b.push(byte);
        if byte == 0xff {
            b.push(0);
        }
    }
    b.extend([0xff, 0xd9]);
    b
}

/// TIFF non compressé à quatre encres, 255 valant toute l'encre. `more` : champs d'octets
/// ajoutés, dans l'ordre de leur numéro et après 332.
pub fn tiff(pixels: &[[u8; 4]], width: u32, ink_set: u16, more: &[(u16, &[u8])]) -> Vec<u8> {
    let height = pixels.len() as u32 / width;
    let short = |tag: u16, v: u16| (tag, 3u16, 1u32, v.to_le_bytes().to_vec());
    let long = |tag: u16, v: u32| (tag, 4u16, 1u32, v.to_le_bytes().to_vec());
    let mut fields = vec![
        long(256, width),
        long(257, height),
        (258, 3, 4, [8u8, 0].repeat(4)),
        short(259, 1),
        short(262, 5),
        long(273, 8),
        short(277, 4),
        long(278, height),
        long(279, pixels.len() as u32 * 4),
        short(332, ink_set),
    ];
    for (tag, bytes) in more {
        fields.push((*tag, 7, bytes.len() as u32, bytes.to_vec()));
    }
    let list = 8 + pixels.len() * 4;
    let mut b = b"II*\0".to_vec();
    b.extend((list as u32).to_le_bytes());
    b.extend(pixels.iter().flatten());
    b.extend((fields.len() as u16).to_le_bytes());
    let mut far = Vec::new();
    let end = list + 2 + 12 * fields.len() + 4;
    for (tag, kind, count, mut value) in fields {
        b.extend(tag.to_le_bytes());
        b.extend(kind.to_le_bytes());
        b.extend(count.to_le_bytes());
        value.resize(value.len().max(4).next_multiple_of(4), 0);
        if value.len() > 4 {
            b.extend(((end + far.len()) as u32).to_le_bytes());
            far.extend(value);
        } else {
            b.extend(value);
        }
    }
    b.extend([0; 4]);
    b.extend(far);
    b
}
