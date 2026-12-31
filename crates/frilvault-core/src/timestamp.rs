use jiff::Timestamp;
use serde::Serializer;

/// Writes a timestamp with 0, 3, 6, or 9 fractional digits.
///
/// jiff trims trailing zeros by default. Vault files already use fixed groups of
/// digits, and editors sort these values as text, so the width must not vary.
///
/// 타임스탬프의 소수 자릿수를 0, 3, 6, 9 중 하나로 고정해 저장합니다.
///
/// jiff는 기본적으로 끝의 0을 생략합니다. 기존 vault 파일은 고정 자릿수를 쓰고
/// 에디터가 이 값을 문자열로 정렬하므로 자릿수가 달라지면 안 됩니다.
pub(crate) fn serialize<S: Serializer>(
    timestamp: &Timestamp,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    let precision = match timestamp.subsec_nanosecond() {
        0 => 0,
        nanos if nanos % 1_000_000 == 0 => 3,
        nanos if nanos % 1_000 == 0 => 6,
        _ => 9,
    };

    serializer.collect_str(&format_args!("{timestamp:.precision$}"))
}
