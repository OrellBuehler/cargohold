use cargohold_contracts::{Document, Error, Result, Segment, SegmentLimits, Value};
use http::StatusCode;
use serde::{Deserialize, Serialize};

const CONCURRENCY: u64 = 4;
const SAFE_INTEGER: u64 = (1 << 53) - 1;
const SEGMENT_SIZE: u64 = 16 * 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transfer {
    pub concurrency: u64,
    pub segments: Vec<Segment>,
}

pub fn plan_segments(options: &Document, limits: &SegmentLimits, size: u64) -> Result<Transfer> {
    let refuse = |message: &str| Err(Error::api(message, StatusCode::BAD_REQUEST));
    if size == 0 || size > SAFE_INTEGER {
        return refuse("Segmented uploads require a non-empty file with a known size.");
    }
    if size > limits.maximum_object_size {
        return refuse("File is larger than the storage provider allows.");
    }
    let option = |name: &str| options.get(name).and_then(Value::as_u64);
    let preferred = option("preferredSegmentSize")
        .or(limits.recommended_segment_size)
        .unwrap_or(SEGMENT_SIZE)
        .min(limits.maximum_segment_size);
    let required = size
        .div_ceil(limits.maximum_segment_count)
        .max(limits.minimum_segment_size);
    let step = limits.segment_size_granularity.max(1);
    let largest = limits.maximum_segment_size;
    let sizes = [
        preferred.max(required).next_multiple_of(step),
        largest / step * step,
    ];
    let fitting = sizes
        .into_iter()
        .find(|length| (required..=largest).contains(length));
    let Some(length) = fitting else {
        return refuse("File cannot be split within the storage provider segment limits.");
    };
    let starts = (0..size).step_by(usize::try_from(length)?);
    let segments = starts.zip(1..).map(|(start, number)| Segment {
        end: size.min(start + length),
        number,
        start,
    });
    let concurrency = option("concurrency").unwrap_or(CONCURRENCY);
    Ok(Transfer {
        concurrency: match limits.is_ordered {
            true => 1,
            false => concurrency.min(limits.maximum_concurrency).max(1),
        },
        segments: segments.collect(),
    })
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::document;

    use super::*;

    const MIB: u64 = 1024 * 1024;
    const GIB: u64 = 1024 * MIB;
    const S3: SegmentLimits = SegmentLimits {
        is_ordered: false,
        maximum_concurrency: 8,
        maximum_object_size: 5 * 1024 * GIB,
        maximum_segment_count: 10_000,
        maximum_segment_size: 5 * GIB,
        minimum_segment_size: 5 * MIB,
        recommended_segment_size: None,
        segment_size_granularity: 1,
    };

    fn length(options: &Document, limits: &SegmentLimits, size: u64) -> u64 {
        plan_segments(options, limits, size).unwrap().segments[0].end
    }

    fn preferred(size: u64) -> Document {
        document! { "preferredSegmentSize": size }
    }

    #[test]
    fn segments_cover_the_file_once() {
        let size = 100 * MIB + 3;
        let plan = plan_segments(&Document::new(), &S3, size).unwrap();
        assert_eq!(plan.concurrency, 4);
        assert_eq!(plan.segments.len(), 7);
        let mut end = 0;
        for (segment, number) in plan.segments.iter().zip(1..) {
            assert_eq!((segment.start, segment.number), (end, number));
            end = segment.end;
        }
        assert_eq!(end, size);
    }

    #[test]
    fn the_limits_of_the_provider_win() {
        let none = Document::new();
        assert_eq!(length(&none, &S3, 100 * MIB), 16 * MIB);
        assert_eq!(length(&none, &S3, 500 * GIB), (500 * GIB).div_ceil(10_000));
        assert_eq!(length(&preferred(MIB), &S3, 100 * MIB), 5 * MIB);
        assert_eq!(length(&preferred(6 * GIB), &S3, 100 * MIB), 100 * MIB);
        let recommended = SegmentLimits {
            recommended_segment_size: Some(8 * MIB),
            ..S3
        };
        assert_eq!(length(&none, &recommended, 100 * MIB), 8 * MIB);
        assert_eq!(
            length(&preferred(24 * MIB), &recommended, 100 * MIB),
            24 * MIB
        );
        let coarse = SegmentLimits {
            segment_size_granularity: 256 * 1024,
            ..S3
        };
        let length_up = length(&preferred(10 * MIB + 1), &coarse, 100 * MIB);
        assert_eq!(length_up, 10 * MIB + 256 * 1024);
        let small = SegmentLimits {
            maximum_segment_size: 50 * MIB + 1,
            segment_size_granularity: MIB,
            ..S3
        };
        assert_eq!(length(&preferred(100 * MIB), &small, 200 * MIB), 50 * MIB);
        let ordered = SegmentLimits {
            is_ordered: true,
            ..S3
        };
        let concurrency = |limits: &SegmentLimits| {
            let options = document! { "concurrency": 32 };
            let plan = plan_segments(&options, limits, 100 * MIB);
            plan.unwrap().concurrency
        };
        assert_eq!((concurrency(&S3), concurrency(&ordered)), (8, 1));
    }

    #[test]
    fn a_file_that_does_not_fit_is_refused() {
        let refusal = |limits: &SegmentLimits, size: u64| {
            let plan = plan_segments(&Document::new(), limits, size);
            plan.unwrap_err().message.clone()
        };
        let small = SegmentLimits {
            maximum_object_size: GIB,
            maximum_segment_count: 2,
            maximum_segment_size: 10 * MIB,
            ..S3
        };
        assert!(refusal(&small, GIB + 1).contains("larger than the storage provider allows"));
        assert!(refusal(&small, 30 * MIB).contains("segment limits"));
        assert!(refusal(&S3, 0).contains("non-empty"));
    }
}
