//! Fixed-profile structural and candidate rejection behavior, without native IO.
use kinetra_core::{
    ImagePixel, LandmarkPixelDetection, VisionContractError, WorldEntityConfidence,
};
use kinetra_onnx::*;

fn probabilities(rectangles: &[[usize; 4]], value: f32) -> OnnxVisionProbabilities {
    let mut values = [0.0; 4096];
    for &[x0, y0, x1, y1] in rectangles {
        for y in y0..=y1 {
            for x in x0..=x1 {
                values[y * 64 + x] = value;
            }
        }
    }
    OnnxVisionProbabilities::new(values).expect("finite probabilities")
}

#[test]
fn extractor_accepts_only_one_component_and_never_reuses_previous_frame() {
    let mut extractor = OnnxLandmarkExtractor::new();
    let valid = probabilities(&[[35, 30, 45, 40]], 0.95);
    let detection = extractor.extract(&valid).expect("single component");
    assert_eq!(detection.bounds(), [35, 30, 45, 40]);
    assert_eq!(detection.area(), 121);
    assert_eq!(
        detection.centroid(),
        ImagePixel::new(40.0, 35.0).expect("pixel")
    );
    assert!((detection.confidence().get() - 0.95).abs() < 1e-7);
    assert_eq!(
        extractor.extract(&probabilities(&[], 0.0)),
        Err(OnnxVisionDecodeError::NoCandidate)
    );
    assert_eq!(
        extractor.extract(&probabilities(&[[35, 30, 45, 40], [2, 2, 2, 2]], 0.95)),
        Err(OnnxVisionDecodeError::MultipleCandidates)
    );
    assert_eq!(extractor.extract(&valid), Ok(detection));
}

#[test]
fn frozen_area_confidence_and_inclusive_probability_thresholds() {
    let mut extractor = OnnxLandmarkExtractor::default();
    for (rectangle, expected) in [
        ([10, 10, 11, 13], Err(OnnxVisionDecodeError::Area)),
        ([10, 10, 12, 12], Ok(9)),
        ([10, 10, 41, 41], Ok(1024)),
        ([10, 10, 42, 41], Err(OnnxVisionDecodeError::Area)),
    ] {
        assert_eq!(
            extractor
                .extract(&probabilities(&[rectangle], 1.0))
                .map(LandmarkPixelDetection::area),
            expected
        );
    }
    assert_eq!(
        extractor.extract(&probabilities(&[[10, 10, 12, 12]], 0.8)),
        Err(OnnxVisionDecodeError::LowConfidence)
    );
    assert_eq!(
        extractor.extract(&probabilities(&[[10, 10, 12, 12]], 0.799_999)),
        Err(OnnxVisionDecodeError::NoCandidate)
    );
    assert_eq!(
        extractor.extract(&probabilities(&[[10, 10, 12, 12]], 0.899)),
        Err(OnnxVisionDecodeError::LowConfidence)
    );
    // float32 0.9 is slightly below the frozen float64 mean threshold.
    assert_eq!(
        extractor.extract(&probabilities(&[[10, 10, 12, 12]], 0.9)),
        Err(OnnxVisionDecodeError::LowConfidence)
    );
    assert!(
        extractor
            .extract(&probabilities(&[[10, 10, 12, 12]], 0.900_000_04))
            .is_ok()
    );
}

#[test]
fn edges_diagonal_contacts_and_full_image_reject_without_queue_overflow() {
    let mut extractor = OnnxLandmarkExtractor::new();
    for rectangle in [
        [0, 20, 2, 22],
        [20, 0, 22, 2],
        [61, 20, 63, 22],
        [20, 61, 22, 63],
        [0, 0, 63, 63],
    ] {
        assert_eq!(
            extractor.extract(&probabilities(&[rectangle], 1.0)),
            Err(OnnxVisionDecodeError::BorderTruncated)
        );
    }
    assert_eq!(
        extractor.extract(&probabilities(&[[10, 10, 12, 12], [13, 13, 15, 15]], 1.0)),
        Err(OnnxVisionDecodeError::MultipleCandidates)
    );
    // Adjacent flattened indices at opposite row edges are not neighbors.
    assert_eq!(
        extractor.extract(&probabilities(&[[63, 10, 63, 10], [0, 11, 0, 11]], 1.0)),
        Err(OnnxVisionDecodeError::MultipleCandidates)
    );
    let mut values = [0.0; 4096];
    for y in 1..63 {
        for x in 1..63 {
            if (x + y) % 2 == 0 {
                values[y * 64 + x] = 1.0;
            }
        }
    }
    assert_eq!(
        extractor.extract(&OnnxVisionProbabilities::new(values).expect("map")),
        Err(OnnxVisionDecodeError::MultipleCandidates)
    );
}

#[test]
fn component_centroid_is_unweighted_and_shape_need_not_be_a_rectangle() {
    let mut extractor = OnnxLandmarkExtractor::new();
    let mut values = [0.0; 4096];
    for x in 10..=14 {
        values[10 * 64 + x] = 1.0;
    }
    for y in 11..=14 {
        values[y * 64 + 10] = 0.8;
    }
    let detection = extractor
        .extract(&OnnxVisionProbabilities::new(values).expect("map"))
        .expect("L marker");
    assert_eq!(detection.area(), 9);
    assert!((detection.centroid().x() - 100.0 / 9.0).abs() < 1e-12);
    assert!((detection.centroid().y() - 100.0 / 9.0).abs() < 1e-12);
    assert!((detection.confidence().get() - 8.2 / 9.0).abs() < 1e-7);
}

#[test]
fn domain_detection_rejects_impossible_bounds_area_and_centroid() {
    let confidence = WorldEntityConfidence::new(0.95).expect("confidence");
    let center = ImagePixel::new(20.0, 20.0).expect("center");
    for (bounds, area) in [
        ([19, 19, 21, 21], 0),
        ([19, 19, 21, 21], 10),
        ([21, 19, 19, 21], 1),
        ([19, 19, 64, 21], 1),
        ([21, 21, 22, 22], 4),
    ] {
        assert_eq!(
            LandmarkPixelDetection::new(bounds, area, center, confidence),
            Err(VisionContractError::InvalidDetection)
        );
    }
    assert!(LandmarkPixelDetection::new([20, 20, 20, 20], 1, center, confidence).is_ok());
}
