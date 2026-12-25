//! Petits modèles ONNX écrits à la main, pour les essais.

pub fn varint(mut n: u64) -> Vec<u8> {
    let mut out = Vec::new();
    while n > 0x7f {
        out.push(n as u8 | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
    out
}

pub fn number(name: u64, value: u64) -> Vec<u8> {
    [varint(name << 3), varint(value)].concat()
}

pub fn field(name: u64, inside: &[u8]) -> Vec<u8> {
    let head = [varint(name << 3 | 2), varint(inside.len() as u64)].concat();
    [&head, inside].concat()
}

/// Un calcul ; ses entrées sont séparées par des virgules.
pub fn node(kind: &str, inputs: &str, output: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for name in inputs.split(',') {
        out.extend(field(1, name.as_bytes()));
    }
    out.extend(field(2, output.as_bytes()));
    out.extend(field(4, kind.as_bytes()));
    out
}

pub fn weights(name: &str, values: &[f32]) -> Vec<u8> {
    let raw: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
    let size = number(1, values.len() as u64);
    [
        size,
        number(2, 1),
        field(8, name.as_bytes()),
        field(9, &raw),
    ]
    .concat()
}

/// Image `[1, 3, hauteur, largeur]`.
fn value(name: &str, size: [Option<u64>; 2]) -> Vec<u8> {
    let side = |n: Option<u64>| {
        let inside = n.map_or_else(|| field(2, b"n"), |n| number(1, n));
        field(1, &inside)
    };
    let sides = [Some(1), Some(3), size[0], size[1]].map(side).concat();
    let kind = field(1, &[number(1, 1), field(2, &sides)].concat());
    [field(1, name.as_bytes()), field(2, &kind)].concat()
}

/// Modèle qui reçoit `x` et rend `y`.
pub fn model(
    version: u64,
    nodes: &[Vec<u8>],
    tensors: &[Vec<u8>],
    input: [Option<u64>; 2],
    output: [Option<u64>; 2],
) -> Vec<u8> {
    let mut graph: Vec<u8> = nodes.iter().flat_map(|n| field(1, n)).collect();
    graph.extend(field(2, b"essai"));
    graph.extend(tensors.iter().flat_map(|t| field(5, t)));
    graph.extend(field(11, &value("x", input)));
    graph.extend(field(12, &value("y", output)));
    let words = field(8, &number(2, version));
    [number(1, 8), field(7, &graph), words].concat()
}

/// Rend l'image telle quelle. Un commentaire de cette longueur le rend plus gros.
pub fn same(extra: usize) -> Vec<u8> {
    let small = model(13, &[node("Identity", "x", "y")], &[], [None; 2], [None; 2]);
    let text: Vec<u8> = (0..extra).map(|n| b'a' + (n * n / 7 % 26) as u8).collect();
    [small, field(6, &text)].concat()
}

/// Double la largeur et la hauteur, chaque point répété.
pub fn twice() -> Vec<u8> {
    let resize = [
        node("Resize", "x,,s", "y"),
        field(5, &attribute("mode", "nearest")),
        field(
            5,
            &attribute("coordinate_transformation_mode", "asymmetric"),
        ),
        field(5, &attribute("nearest_mode", "floor")),
    ];
    let scales = weights("s", &[1.0, 1.0, 2.0, 2.0]);
    model(13, &[resize.concat()], &[scales], [None; 2], [None; 2])
}

/// Rend le négatif : bien formé, mais ce n'est plus la même image.
pub fn negative() -> Vec<u8> {
    let steps = [node("Neg", "x", "n"), node("Add", "n,one", "y")];
    model(13, &steps, &[weights("one", &[1.0])], [None; 2], [None; 2])
}

fn attribute(name: &str, value: &str) -> Vec<u8> {
    let (name, value) = (name.as_bytes(), value.as_bytes());
    [field(1, name), field(4, value), number(20, 3)].concat()
}
