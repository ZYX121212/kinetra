"""Train/freeze an original bounded synthetic RGB marker classifier.

This is a learned color-marker segmentation example, not general object
recognition or a real-camera accuracy claim. All images/masks are original
Kinetra assets under the repository's MIT OR Apache-2.0 license.
"""

import argparse
import hashlib
import importlib.metadata
import json
import platform
from pathlib import Path

import numpy as np
import onnx
from onnx import TensorProto, helper, numpy_helper

SEED = 703064
SIDE = 64
STEPS = 2000
RATE = 1.5
THRESHOLD = 0.8
MINIMUM_IOU = 0.98


def digest(data):
    return hashlib.sha256(data).hexdigest()


def scene(rng, index, validation):
    """Generate labeled finite rectangles over varied non-marker backgrounds."""
    palette = np.array([[35, 55, 170], [45, 170, 50], [190, 185, 35],
                        [180, 40, 185], [30, 30, 30], [190, 190, 190]], dtype=np.int16)
    image = np.empty((SIDE, SIDE, 3), dtype=np.int16)
    for row in range(0, SIDE, 8):
        image[row:row + 8] = palette[(index + row // 8) % len(palette)]
    image += rng.integers(-12, 13, image.shape, dtype=np.int16)
    mask = np.zeros((SIDE, SIDE), dtype=np.uint8)
    profile = index % 4 if validation else index % 6
    if validation and index == 0:
        boxes = [[35, 30, 46, 41]]  # pixel centroid (40,35), held-out known image
    elif profile == 0:
        boxes = []
    elif profile == 2:
        boxes = [[8, 9, 18, 21], [42, 40, 53, 50]]
    elif profile == 3:
        boxes = [[0, 24, 10, 37]]
    else:
        x, y = map(int, rng.integers(8, 43, 2))
        w, h = map(int, rng.integers(8, 15, 2))
        boxes = [[x, y, x + w, y + h]]
    for x0, y0, x1, y1 in boxes:
        marker = np.array([rng.integers(205, 246), rng.integers(20, 56),
                           rng.integers(20, 56)], dtype=np.int16)
        image[y0:y1, x0:x1] = marker + rng.integers(-8, 9, (y1-y0, x1-x0, 3))
        mask[y0:y1, x0:x1] = 1
    return np.clip(image, 0, 255).astype(np.uint8), mask, boxes


def probability(image, weights):
    rgb = image.astype(np.float32) / np.float32(255.0)
    logits = (rgb * weights[:3]).sum(axis=-1, dtype=np.float32) + weights[3]
    return (np.float32(1.0) / (np.float32(1.0) + np.exp(-logits))).astype(np.float32)


def build(destination):
    rng = np.random.Generator(np.random.PCG64(SEED))
    training = [scene(rng, i, False) for i in range(64)]
    validation_rng = np.random.Generator(np.random.PCG64(SEED + 1))
    validation = [scene(validation_rng, i, True) for i in range(32)]
    x = np.concatenate([image.reshape(-1, 3) for image, _, _ in training]).astype(np.float64) / 255.0
    y = np.concatenate([mask.reshape(-1) for _, mask, _ in training]).astype(np.float64)
    positive = np.flatnonzero(y == 1)
    negative = np.flatnonzero(y == 0)
    # Training only: fixed class-balanced sample, no validation pixels fitted.
    indices = np.concatenate([rng.choice(positive, 8192, replace=True),
                              rng.choice(negative, 8192, replace=False)])
    features = np.column_stack([x[indices], np.ones(len(indices))])
    labels = y[indices]
    weights = np.zeros(4, dtype=np.float64)
    losses = []
    for step in range(STEPS):
        logits = features @ weights
        predicted = 1.0 / (1.0 + np.exp(-logits))
        if step in [0, 99, 499, 999, STEPS - 1]:
            losses.append(dict(step=step, binary_cross_entropy=float(np.mean(np.logaddexp(0, logits) - labels * logits))))
        weights -= RATE * (features.T @ (predicted - labels)) / len(labels)
    weights = weights.astype(np.float32)
    metrics = []
    for image, mask, _ in validation:
        predicted = probability(image, weights) >= THRESHOLD
        truth = mask.astype(bool)
        tp, fp, fn = int((predicted & truth).sum()), int((predicted & ~truth).sum()), int((~predicted & truth).sum())
        union = tp + fp + fn
        metrics.append(dict(tp=tp, fp=fp, fn=fn, iou=tp / union if union else 1.0))
    if min(row['iou'] for row in metrics) < MINIMUM_IOU:
        raise RuntimeError('frozen held-out segmentation quality gate failed')
    destination.mkdir(parents=True, exist_ok=True)
    files = {}
    records = []

    def write(name, data):
        (destination / name).write_bytes(data)
        files[name] = dict(bytes=len(data), sha256=digest(data))

    for split, frames in [('train', training), ('validation', validation)]:
        for index, (image, mask, boxes) in enumerate(frames):
            prefix = f'{split}_{index:02d}'
            write(prefix + '.rgb', image.tobytes())
            write(prefix + '.mask', mask.tobytes())
            records.append(dict(split=split, index=index, image=prefix+'.rgb', mask=prefix+'.mask', boxes_xyxy_exclusive=boxes))
    graph = helper.make_graph([
        helper.make_node('Conv', ['landmark_rgb', 'weights', 'bias'], ['logits'], kernel_shape=[1, 1]),
        helper.make_node('Sigmoid', ['logits'], ['landmark_probabilities']),
    ], 'kinetra_trained_rgb_marker_v1',
        [helper.make_tensor_value_info('landmark_rgb', TensorProto.FLOAT, [1, 3, 64, 64])],
        [helper.make_tensor_value_info('landmark_probabilities', TensorProto.FLOAT, [1, 1, 64, 64])],
        [numpy_helper.from_array(weights[:3].reshape(1, 3, 1, 1), name='weights'),
         numpy_helper.from_array(weights[3:].reshape(1), name='bias')])
    model = helper.make_model(graph, producer_name='kinetra', producer_version='0.7.0',
                              opset_imports=[helper.make_opsetid('', 13)])
    model.ir_version = 10
    onnx.checker.check_model(model)
    write('landmark_rgb_v1.onnx', model.SerializeToString(deterministic=True))
    # Valid original negative schema fixtures: load must reject these even when
    # their descriptor digest is correct. They are not perception models.
    for name, element, shape, node in [
        ('reject_float64.onnx', TensorProto.DOUBLE, [1, 3, 64, 64],
         helper.make_node('ReduceMean', ['landmark_rgb'], ['landmark_probabilities'], axes=[1], keepdims=1)),
        ('reject_input_shape.onnx', TensorProto.FLOAT, [1, 3, 32, 32],
         helper.make_node('ReduceMean', ['landmark_rgb'], ['landmark_probabilities'], axes=[1], keepdims=1)),
    ]:
        output_shape = [1, 1, shape[2], shape[3]]
        rejected = helper.make_model(helper.make_graph([node], name,
            [helper.make_tensor_value_info('landmark_rgb', element, shape)],
            [helper.make_tensor_value_info('landmark_probabilities', element, output_shape)]),
            producer_name='kinetra-negative-schema', opset_imports=[helper.make_opsetid('', 13)])
        rejected.ir_version = 10
        onnx.checker.check_model(rejected)
        write(name, rejected.SerializeToString(deterministic=True))
    write('known_probabilities.f32le', probability(validation[0][0], weights).astype('<f4').tobytes())
    manifest = dict(profile='synthetic-color-marker-v1', license='MIT OR Apache-2.0',
        task='red marker segmentation; not arbitrary object recognition', real_camera_qualified=False,
        seed=SEED, validation_seed=SEED+1, generator_sha256=digest(Path(__file__).read_bytes()),
        python=platform.python_version(),
        environment={name: importlib.metadata.version(name) for name in ['numpy','onnx','protobuf','ml_dtypes','typing_extensions']},
        training=dict(algorithm='class-balanced full-batch logistic BCE gradient descent', steps=STEPS,
                      learning_rate=RATE, sample_count=len(labels), initial_weights=[0,0,0,0], weights=weights.tolist(), losses=losses),
        validation=dict(images=32, threshold=THRESHOLD, minimum_iou_gate=MINIMUM_IOU,
                        minimum_observed_iou=min(row['iou'] for row in metrics), per_image=metrics),
        input=dict(name='landmark_rgb',shape=[1,3,64,64],type='float32',preprocessing='RGB8 / 255, NCHW, no resize'),
        output=dict(name='landmark_probabilities',shape=[1,1,64,64],type='float32'),
        known_image='validation_00.rgb', known_output='known_probabilities.f32le',
        records=records, files=files)
    (destination/'manifest.json').write_text(json.dumps(manifest,indent=2,sort_keys=True)+'\n')
    print(json.dumps(dict(model_sha256=files['landmark_rgb_v1.onnx']['sha256'],
                         minimum_held_out_iou=manifest['validation']['minimum_observed_iou'],
                         weights=weights.tolist(), destination=str(destination))))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, default=Path(__file__).resolve().parents[1]/'resources'/'visual_landmark_v1')
    build(parser.parse_args().output)
