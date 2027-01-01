"""A 3D model and its motions as the bytes the graphics card takes, which viewer/src/readModel.ts hands on as they are."""
import numpy as np

# viewer/src/model.ts BYTES
VERTEX = np.dtype([("point", "<f4", 3), ("uv", "<f4", 2), ("joints", "u1", 4), ("weights", "<u2", 4)])
# of the vertices and frames, the ones the reach is told from, and what is added to be sure
EVERY_VERTEX, EVERY_FRAME, SPARE = 23, 5, 1.3


def _reach(model, bones: np.ndarray) -> float:
    """No pose goes further from the middle."""
    some = slice(None, None, EVERY_VERTEX)
    points = np.c_[model.points[some], np.ones(len(model.points[some]))]
    posed = np.einsum("fvkij,vj,vk->fvi", bones[::EVERY_FRAME][:, model.joints[some]], points, model.weights[some])
    return float(np.linalg.norm(posed, axis=2).max()) * SPARE or 1.0


def pack(model, motions: dict, uvs: np.ndarray) -> tuple[dict, bytes]:
    """What the JSON file says of the model, and the model's own file: its vertices, then a row of bones per frame of all
    motions, a 3 x 4 matrix each, then three vertices per triangle. `motions`: {action: {"rate", "start", "scale", "bones"}},
    from read_motion; `uvs`: in pixels of the part's image."""
    vertices = np.zeros(len(model.points), VERTEX)
    vertices["point"], vertices["uv"], vertices["joints"] = model.points, uvs, model.joints
    vertices["weights"] = np.rint(np.clip(model.weights, 0, 1) * 65_535)
    about, first = {}, 0
    for action, motion in motions.items():
        count = len(motion["bones"])
        about[action] = {**{k: motion[k] for k in ("rate", "start", "scale")}, "first": first, "count": count}
        first += count
    bones = np.concatenate([m["bones"] for m in motions.values()])
    about = {"vertices": len(vertices), "bones": bones.shape[1], "corners": model.corners.size,
             "reach": round(_reach(model, bones), 4), "motions": about}
    return about, vertices.tobytes() + bones.astype("<f4").tobytes() + model.corners.astype("<u2").tobytes()
