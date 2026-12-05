use std::cmp::Ordering;

use crate::PalaceError;

/// An ordered list of signed position components.
#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct Position(Vec<i64>);

impl Position {
    /// Stores the supplied components.
    pub fn from_vec(components: Vec<i64>) -> Self {
        Self(components)
    }

    /// Copies the supplied components.
    pub fn from_slice(components: &[i64]) -> Self {
        Self(components.to_vec())
    }

    /// Returns the components.
    pub fn as_slice(&self) -> &[i64] {
        &self.0
    }

    /// Encodes the components as bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        Vec::new()
    }

    /// Decodes bytes into a position.
    pub fn from_bytes(_bytes: &[u8]) -> Result<Self, PalaceError> {
        Ok(Self(Vec::new()))
    }
}

impl From<Vec<i64>> for Position {
    fn from(components: Vec<i64>) -> Self {
        Self::from_vec(components)
    }
}

impl From<&[i64]> for Position {
    fn from(components: &[i64]) -> Self {
        Self::from_slice(components)
    }
}

impl Ord for Position {
    fn cmp(&self, other: &Self) -> Ordering {
        other.0.cmp(&self.0)
    }
}

impl PartialOrd for Position {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[cfg(test)]
fn p(components: &[i64]) -> Position {
    Position::from_slice(components)
}

#[test]
fn position_order_matches_prefix_rule() {
    let mut positions = vec![p(&[2, 5]), p(&[2, 5, 3]), p(&[2, 6]), p(&[2, 4]), p(&[3])];
    positions.sort();
    assert_eq!(
        positions,
        vec![p(&[2, 4]), p(&[2, 5]), p(&[2, 5, 3]), p(&[2, 6]), p(&[3])]
    );
    assert!(p(&[2, 5]) < p(&[2, 5, -1]));
    assert!(p(&[2, 5]) < p(&[2, 5, 0]));
}

#[test]
fn position_bytes_are_sign_flipped_big_endian() {
    for (components, bytes) in [
        (vec![], vec![]),
        (vec![i64::MIN], vec![0; 8]),
        (
            vec![-1],
            vec![0x7f, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
        ),
        (vec![0], vec![0x80, 0, 0, 0, 0, 0, 0, 0]),
        (vec![1], vec![0x80, 0, 0, 0, 0, 0, 0, 1]),
        (vec![i64::MAX], vec![0xff; 8]),
    ] {
        assert_eq!(Position::from_vec(components).to_bytes(), bytes);
    }
    assert!(p(&[]) < p(&[i64::MIN]));
    let prefix = p(&[2, 5]).to_bytes();
    assert!(p(&[2, 5, -1]).to_bytes().starts_with(&prefix));
    assert!(p(&[2, 5, 0]).to_bytes().starts_with(&prefix));
}

#[test]
fn position_roundtrip_decodes_minus_one_two_five() {
    let position = p(&[-1, 2, 5]);
    assert_eq!(Position::from_bytes(&position.to_bytes()), Ok(position));
}

#[test]
fn from_bytes_rejects_length_not_multiple_of_eight() {
    for length in [1, 7, 9] {
        let result = Position::from_bytes(&vec![0; length]);
        assert_eq!(result, Err(PalaceError::InvalidPosition));
        assert_eq!(result.unwrap_err().code(), "invalid_position");
    }
    for length in [0, 8, 16] {
        assert!(Position::from_bytes(&vec![0; length]).is_ok());
    }
}

#[test]
fn byte_order_equals_position_order() {
    let mut positions = vec![
        p(&[]),
        p(&[-1]),
        p(&[0]),
        p(&[1]),
        p(&[2, 4]),
        p(&[2, 5]),
        p(&[2, 5, -1]),
        p(&[2, 5, 0]),
        p(&[2, 5, 3]),
        p(&[2, 6]),
        p(&[3]),
        p(&[i64::MIN]),
        p(&[i64::MAX]),
        p(&[i64::MIN, i64::MAX]),
        p(&[0, i64::MIN]),
    ];
    let mut state = 0xF1A7_C0DE_5EED_u64;
    let mut component_index = 0;
    fn next(state: &mut u64) -> u64 {
        *state ^= *state << 13;
        *state ^= *state >> 7;
        *state ^= *state << 17;
        *state
    }
    let extremes = [i64::MIN, -1, 0, 1, i64::MAX];
    for _ in 0..64 {
        let length = (next(&mut state) % 6) as usize;
        let components = (0..length)
            .map(|_| {
                let value = if component_index % 5 == 0 {
                    extremes[(component_index / 5) % extremes.len()]
                } else {
                    next(&mut state) as i64
                };
                component_index += 1;
                value
            })
            .collect();
        positions.push(Position::from_vec(components));
    }
    for position in &positions {
        let bytes = position.to_bytes();
        assert_eq!(bytes.len(), 8 * position.as_slice().len());
        assert_eq!(Position::from_bytes(&bytes), Ok(position.clone()));
    }
    for left in &positions {
        for right in &positions {
            assert_eq!(
                left.cmp(right),
                left.to_bytes().cmp(&right.to_bytes()),
                "order differs for {left:?} and {right:?}"
            );
        }
    }
}
