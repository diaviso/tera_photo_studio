"""Refait en ONNX les deux modèles de MediaPipe, à partir des fichiers de Google.

python -I tools/models/convert.py <modèle.tflite>... <dossier de sortie>

Le fichier donné est reconnu à son empreinte. Rien n'est écrit si le résultat n'a pas
l'empreinte attendue.
"""

import hashlib
import sys
from pathlib import Path

import numpy as np
import onnx
from ai_edge_litert import schema_py_generated as tfl
from onnx import TensorProto, helper, numpy_helper

# Par empreinte du fichier de Google : nom du résultat, son empreinte, puis les noms que
# l'application donne aux entrées et aux sorties.
MODELS = {
    "3698b18f063835bc609069ef052228fbe86d9c9a6dc8dcb7c7c2d69aed2b181b": (
        "blaze_face_full_range",
        "c194fd330a1b369664c2036805b0a31b96ef7d3bea0ced45da52906cfc554d0c",
        ["image", "boxes", "scores"],
    ),
    "c6748b1253a99067ef71f7e26ca71096cd449baefa8f101900ea23016507e0e0": (
        "selfie_multiclass_256x256",
        "4183657e28e9b1226015e3a28386bffa510aa9aeb13afb7b726dd76f15451fe5",
        ["input_29", "Identity"],
    ),
}
NOTICE = (
    "Converti en ONNX pour TeraPhoto Studio ; calculs et poids inchangés. "
    "Original : {name}.tflite, MediaPipe, Google, licence Apache-2.0, SHA-256 {sha256}."
)

Op, Activation = tfl.BuiltinOperator, tfl.ActivationFunctionType
TYPES = {
    tfl.TensorType.FLOAT32: np.float32,
    tfl.TensorType.FLOAT16: np.float16,
    tfl.TensorType.INT32: np.int32,
}
# Ordre des axes en mémoire, dit avec les numéros de Google : image, ligne, colonne, canal.
# ONNX calcule avec les canaux avant les lignes.
LAST, FIRST = (0, 1, 2, 3), (0, 3, 1, 2)


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def only(options, **known) -> None:
    """Refuse un réglage que ces deux modèles n'utilisent pas, plutôt que de le deviner."""
    for key, value in known.items():
        if getattr(options, key) != value:
            raise ValueError(f"réglage non prévu : {key} = {getattr(options, key)}")


def margins(total: list[int]) -> list[int]:
    """Marges haut, gauche, bas, droite. La case impaire va en bas ou à droite."""
    total = [max(n, 0) for n in total]
    return [n // 2 for n in total] + [n - n // 2 for n in total]


class Graph:
    """Traduit un modèle de Google, opération par opération.

    `t12` est le tenseur 12 du fichier de Google, `t12_c` le même avec les canaux d'abord,
    `w12` un poids.
    """

    def __init__(self, data: bytes, names: list[str]) -> None:
        model = tfl.ModelT.InitFromPackedBuf(data, 0)
        (graph,) = model.subgraphs
        self.codes = [
            max(c.builtinCode, c.deprecatedBuiltinCode) for c in model.operatorCodes
        ]
        self.shapes = [tuple(map(int, t.shape)) for t in graph.tensors]
        self.constants = {}
        for i, tensor in enumerate(graph.tensors):
            values = model.buffers[tensor.buffer].data
            if values is not None and len(values):
                values = np.frombuffer(bytes(values), TYPES[tensor.type])
                self.constants[i] = values.reshape(self.shapes[i])
        self.inputs = [int(i) for i in graph.inputs]
        self.outputs = [int(i) for i in graph.outputs]
        ends = self.inputs + self.outputs
        self.names = dict(zip(ends, names, strict=True))
        self.known = {(i, LAST) for i in self.inputs}
        self.nodes, self.weights = [], {}
        reshapes = [o for o in graph.operators if self.code(o) == Op.RESHAPE]
        self.reshaped = {int(o.inputs[0]) for o in reshapes}
        for operator in graph.operators:
            self.translate(operator)
        for i in self.outputs:
            self.get(i, LAST)

    def code(self, operator) -> int:
        return self.codes[operator.opcodeIndex]

    def name(self, i: int, order: tuple) -> str:
        return f"t{i}_c" if order == FIRST else self.names.get(i, f"t{i}")

    def emit(self, kind: str, inputs: list, i: int, order: tuple, **settings) -> None:
        """Ajoute l'opération qui calcule le tenseur `i`, rangé dans cet ordre."""
        name = self.name(i, order)
        self.nodes.append(helper.make_node(kind, inputs, [name], name, **settings))
        self.known.add((i, order))

    def move(self, i: int, order: tuple, to: int, wanted: tuple, axes=LAST) -> None:
        """Transpose `i` en `to`, changement d'ordre compris."""
        turn = [order.index(axes[a]) for a in wanted]
        self.emit("Transpose", [self.name(i, order)], to, wanted, perm=turn)

    def get(self, i: int, order: tuple) -> str:
        """Nom du tenseur `i` rangé dans cet ordre ; le range une seule fois au besoin."""
        if (i, order) not in self.known:
            self.move(i, FIRST if order == LAST else LAST, i, order)
        return self.name(i, order)

    def weight(self, name: str, values) -> str:
        if name not in self.weights:
            values = np.ascontiguousarray(values)
            self.weights[name] = numpy_helper.from_array(values, name)
        return name

    def operand(self, i: int) -> str:
        """Terme d'une somme ou d'un produit : un calcul, ou une valeur par canal."""
        if i not in self.constants:
            return self.get(i, FIRST)
        return self.weight(f"w{i}", self.constants[i].reshape(-1, 1, 1))

    def convolve(self, kind: str, ends: list, turn: tuple, options, **more) -> None:
        """Convolution. `turn` range le noyau de Google comme ONNX l'attend."""
        x, kernel, bias, out = ends
        only(options, strideH=options.strideW)
        step, side = options.strideW, self.shapes[kernel][1:3]
        # Côtés de la grande et de la petite image : une convolution transposée agrandit.
        large, small = self.shapes[x][1:3], self.shapes[out][1:3]
        if kind == "ConvTranspose":
            large, small = small, large
        pads = [0] * 4
        if options.padding == tfl.Padding.SAME:
            sides = zip(small, side, large, strict=True)
            pads = margins([(s - 1) * step + k - n for s, k, n in sides])
        inputs = [
            self.get(x, FIRST),
            self.weight(f"w{kernel}", self.constants[kernel].transpose(turn)),
            self.weight(f"w{bias}", self.constants[bias]),
        ]
        more |= {"kernel_shape": side, "strides": [step] * 2, "pads": pads}
        if options.fusedActivationFunction == Activation.RELU:
            name = f"t{out}_a"
            self.nodes.append(helper.make_node(kind, inputs, [name], name, **more))
            self.emit("Relu", [name], out, FIRST)
        else:
            only(options, fusedActivationFunction=Activation.NONE)
            self.emit(kind, inputs, out, FIRST, **more)

    def translate(self, operator) -> None:
        options = operator.builtinOptions
        x, *rest = map(int, operator.inputs)
        (out,) = map(int, operator.outputs)
        match self.code(operator):
            case Op.DEQUANTIZE:
                # Poids gardés sur 16 bits par Google : les mêmes valeurs, sur 32 bits.
                self.constants[out] = self.constants[x].astype(np.float32)
            case Op.CONV_2D:
                only(options, dilationHFactor=1, dilationWFactor=1)
                self.convolve("Conv", [x, *rest, out], (0, 3, 1, 2), options)
            case Op.DEPTHWISE_CONV_2D:
                only(options, dilationHFactor=1, dilationWFactor=1, depthMultiplier=1)
                group = self.shapes[x][3]
                ends = [x, *rest, out]
                self.convolve("Conv", ends, (3, 0, 1, 2), options, group=group)
            case Op.TRANSPOSE_CONV:
                kernel, image, bias = rest
                ends = [image, kernel, bias, out]
                self.convolve("ConvTranspose", ends, (3, 0, 1, 2), options)
            case Op.MAX_POOL_2D:
                only(options, fusedActivationFunction=Activation.NONE)
                only(options, filterWidth=2, filterHeight=2, strideW=2, strideH=2)
                pool = {"kernel_shape": [2, 2], "strides": [2, 2]}
                self.emit("MaxPool", [self.get(x, FIRST)], out, FIRST, **pool)
            case Op.RELU:
                self.emit("Relu", [self.get(x, FIRST)], out, FIRST)
            case Op.ADD | Op.MUL as code:
                only(options, fusedActivationFunction=Activation.NONE)
                kind = "Add" if code == Op.ADD else "Mul"
                self.emit(kind, [self.operand(i) for i in (x, *rest)], out, FIRST)
            case Op.PAD:
                pads = self.constants[rest[0]][list(FIRST)].T.reshape(-1)
                pads = self.weight(f"w{rest[0]}", pads.astype(np.int64))
                self.emit("Pad", [self.get(x, FIRST), pads], out, FIRST)
            case Op.RESIZE_BILINEAR | Op.RESIZE_NEAREST_NEIGHBOR as code:
                only(options, alignCorners=False, halfPixelCenters=True)
                scale, rest = divmod(self.shapes[out][1], self.shapes[x][1])
                if rest or self.shapes[out][2] != scale * self.shapes[x][2]:
                    raise ValueError("agrandissement non entier")
                # Au plus proche et par un facteur entier, chaque case est répétée.
                how = {"mode": "nearest", "nearest_mode": "floor"}
                how["coordinate_transformation_mode"] = "asymmetric"
                if code == Op.RESIZE_BILINEAR:
                    how = {"mode": "linear"}
                    how["coordinate_transformation_mode"] = "half_pixel"
                scales = np.array([1, 1, scale, scale], np.float32)
                inputs = [self.get(x, FIRST), "", self.weight(f"x{scale}", scales)]
                self.emit("Resize", inputs, out, FIRST, **how)
            case Op.SUM:
                only(options, keepDims=True)
                axes = np.atleast_1d(self.constants[rest[0]])
                axes = np.array([FIRST.index(a) for a in axes], np.int64)
                axes = self.weight(f"w{rest[0]}", axes)
                self.emit("ReduceSum", [self.get(x, FIRST), axes], out, FIRST)
            case Op.SOFTMAX:
                only(options, beta=1.0)
                self.emit("Softmax", [self.get(x, LAST)], out, LAST, axis=3)
            case Op.TRANSPOSE:
                axes = self.constants[rest[0]].tolist()
                order = FIRST if (x, FIRST) in self.known else LAST
                self.move(x, order, out, LAST if out in self.reshaped else FIRST, axes)
            case Op.RESHAPE:
                shape = np.array(self.shapes[out], np.int64)
                shape = self.weight("x".join(map(str, shape)), shape)
                self.emit("Reshape", [self.get(x, LAST), shape], out, LAST)
            case code:
                raise ValueError(f"opération non prévue : {code}")

    def model(self, name: str, notice: str) -> onnx.ModelProto:
        def end(i: int):
            kind = TensorProto.FLOAT
            return helper.make_tensor_value_info(
                self.name(i, LAST), kind, self.shapes[i]
            )

        inputs, outputs = map(end, self.inputs), map(end, self.outputs)
        weights = list(self.weights.values())
        graph = helper.make_graph(self.nodes, name, inputs, outputs, weights)
        model = helper.make_model(
            graph,
            ir_version=8,
            opset_imports=[helper.make_opsetid("", 17)],
            producer_name="TeraPhoto Studio",
            doc_string=notice,
        )
        onnx.checker.check_model(model, full_check=True)
        self.check_shapes(model)
        return model

    def check_shapes(self, model: onnx.ModelProto) -> None:
        """Chaque résultat intermédiaire a les dimensions écrites dans le fichier de Google."""
        found = onnx.shape_inference.infer_shapes(model, strict_mode=True).graph
        sizes = {
            v.name: tuple(d.dim_value for d in v.type.tensor_type.shape.dim)
            for v in [*found.input, *found.value_info, *found.output]
        }
        for i, order in self.known:
            shape = self.shapes[i]
            if order == FIRST:
                shape = tuple(shape[a] for a in FIRST)
            if sizes[self.name(i, order)] != shape:
                raise ValueError(f"dimensions différentes : {self.name(i, order)}")


def convert(data: bytes) -> tuple[str, str, bytes]:
    """Rend le nom du résultat, l'empreinte attendue et le contenu."""
    source = digest(data)
    if source not in MODELS:
        raise ValueError(f"empreinte inconnue : {source}")
    name, expected, names = MODELS[source]
    notice = NOTICE.format(name=name, sha256=source)
    model = Graph(data, names).model(name, notice)
    return f"{name}.onnx", expected, model.SerializeToString(deterministic=True)


def main() -> None:
    sys.stdout.reconfigure(encoding="utf-8")
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    *sources, folder = map(Path, sys.argv[1:])
    folder.mkdir(parents=True, exist_ok=True)
    for source in sources:
        name, expected, content = convert(source.read_bytes())
        if digest(content) != expected:
            sys.exit(
                f"{name} : résultat inattendu, rien n'est écrit. {digest(content)}"
            )
        (folder / name).write_bytes(content)
        print(f"{name} : {len(content)} octets, {expected}")


if __name__ == "__main__":
    main()
