"""The vertices of Google's head model in the order of its body model's group `head`: the same ones, numbered otherwise (seen on the real files, 2026-12-25).

Found by place on both models' average person. Only numpy. `python head_order.py` tries it on made-up points.
"""

import pathlib

import numpy as np


def of_body(head: np.ndarray, body_file: pathlib.Path) -> np.ndarray:
    """For each vertex of the group `head` in `gnm_body.npz`, the number of its twin in `head`, the head model's average person."""
    with np.load(body_file) as body:
        names = [n.decode() if isinstance(n, bytes) else str(n) for n in body["vertex_group_names"]]
        group = np.flatnonzero(body["vertex_groups"][names.index("head")] > 0)
        return twins(head, body["template_vertex_positions"][group])


def twins(head: np.ndarray, body: np.ndarray) -> np.ndarray:
    """For each place of `body` the one of `head` there. Each is used once; both may lie apart by a shift."""
    head, body = np.asarray(head, np.float64), np.asarray(body, np.float64)
    if head.shape != body.shape:
        raise ValueError(f"the head model has {len(head)} vertices, the body's group {len(body)}")
    head, body = head - head.mean(axis=0), body - body.mean(axis=0)
    near = np.ptp(head, axis=0).max() * 5e-5  # About 0.015 mm on a head.
    order = np.empty(len(body), np.int64)
    free = np.ones(len(head), bool)
    for i, place in enumerate(body):
        far = np.linalg.norm(head - place, axis=1)
        far[~free] = np.inf
        order[i] = far.argmin()
        if far[order[i]] > near:
            raise ValueError(f"vertex {i} of the body's head has no twin in the head model: other versions of the two?")
        free[order[i]] = False
    return order


if __name__ == "__main__":
    dice = np.random.default_rng(1)
    made_up = dice.random((500, 3)) * 0.3
    mixed = dice.permutation(500)
    assert (twins(made_up, made_up[mixed] + [0.0, 1.5, 0.0]) == mixed).all()
    try:
        twins(made_up, made_up[mixed] + dice.random((500, 3)) * 0.01)
    except ValueError:
        print("ok")
    else:
        raise SystemExit("other points were taken for twins")
