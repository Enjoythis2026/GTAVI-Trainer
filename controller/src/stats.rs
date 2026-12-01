//! Encoded player-resource records and build-specific validation. No Windows I/O.
use crate::Result;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResourceKind {
    Health,
    Stamina,
}

#[derive(Clone, Debug)]
pub struct ResourceRecord {
    pub address: usize,
    pub id: u32,
    pub seed: u32,
    pub value: f32,
    pub cap: f32,
}

#[derive(Clone, Debug)]
pub struct ResourceState {
    pub address: usize,
    pub array: usize,
    pub value: f32,
    pub cap: f32,
    pub cached: f32,
    pub records: Vec<ResourceRecord>,
}

impl ResourceState {
    pub fn needs_refill(&self) -> bool {
        self.value < self.cap || self.cached != self.value
    }

    pub fn same_layout(&self, other: &Self) -> bool {
        self.address == other.address
            && self.array == other.array
            && self.cap == other.cap
            && self.records.len() == other.records.len()
            && self.records.iter().zip(&other.records).all(|(a, b)| {
                a.address == b.address && a.id == b.id && a.seed == b.seed && a.cap == b.cap
            })
    }
}

#[derive(Clone, Debug)]
pub struct PlayerResources {
    pub owner: usize,
    pub handle: u32,
    pub health: ResourceState,
    pub stamina: ResourceState,
}
pub(crate) fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
pub(crate) fn u64_at(b: &[u8], o: usize) -> usize {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap()) as usize
}

pub fn decode(encoded: u32, seed: u32) -> f32 {
    let k = seed.rotate_right(18);
    f32::from_bits(!((encoded ^ k).rotate_right(16).rotate_left((k & 15) + 2)))
}

pub fn encode(value: f32, seed: u32) -> u32 {
    let k = seed.rotate_right(18);
    (!value.to_bits())
        .rotate_right(16)
        .rotate_right((k & 15) + 2)
        ^ k
}
pub(crate) fn record(raw: &[u8], address: usize) -> Result<ResourceRecord> {
    if raw.len() != 68 {
        return Err("Incomplete stat record".into());
    }
    let u = |o| u32_at(raw, o);
    let k = u(16).rotate_right(18);
    let base = f32::from_bits(!((u(12) ^ k).rotate_left((k & 15) + 3).rotate_right(16)));
    let k = u(24).rotate_right(17);
    let limit = f32::from_bits(!((u(20) ^ k).rotate_right(16).rotate_left((k & 15) + 4)));
    let k = u(32).rotate_right(17);
    let multiplier = f32::from_bits(!((u(28) ^ k).rotate_left((k & 15) + 5).rotate_right(16)));
    let key = raw[63].rotate_left(1);
    let flags = (raw[62] ^ key).rotate_left(((key & 3) + 1) as u32);
    let mut cap = base * multiplier;
    if flags & 16 == 0 {
        cap = cap.min(limit)
    }
    let value = decode(u(4), u(8));
    if ![base, limit, multiplier, value, cap]
        .iter()
        .all(|v| v.is_finite())
    {
        return Err("Invalid stat record".into());
    }
    Ok(ResourceRecord {
        address,
        id: u(0),
        seed: u(8),
        value,
        cap,
    })
}

pub fn validate(s: &ResourceState, cap: f32, ids: &[u32]) -> Result<()> {
    if s.records.len() != ids.len() || !s.cap.is_finite() || (s.cap - cap).abs() > 0.001 {
        return Err("Unsupported stat capacity/layout".into());
    }
    for (r, id) in s.records.iter().zip(ids) {
        if r.id != *id
            || !r.value.is_finite()
            || !r.cap.is_finite()
            || r.value < 0.0
            || r.cap < 0.0
            || r.cap > cap + 0.001
            || r.value > r.cap + 0.001
        {
            return Err("Unsupported stat identity/value".into());
        }
    }
    Ok(())
}
// Both layouts were read from the same verified player component. ResourceRecord 10
// adds 50 points; keep rejecting unknown records or capacities.
pub(crate) fn validate_health(s: &ResourceState) -> Result<()> {
    match s.records.len() {
        3 => validate(s, 170.0, &[1, 2, 3]),
        4 => {
            validate(s, 220.0, &[1, 2, 3, 10])?;
            if (s.records[3].cap - 50.0).abs() > 0.001 {
                return Err("Unsupported extra health record".into());
            }
            Ok(())
        }
        _ => Err("Unsupported health record layout".into()),
    }
}
/// Verified stamina bonus: record 11 adds 17 points to the base resource.
pub(crate) fn validate_stamina(resource: &ResourceState) -> Result<()> {
    match resource.records.len() {
        3 => validate(resource, 40.800003, &[4, 5, 6]),
        4 => {
            validate(resource, 57.800003, &[4, 5, 6, 11])?;
            if (resource.records[3].cap - 17.0).abs() > 0.001 {
                return Err("Unsupported extra stamina record".into());
            }
            Ok(())
        }
        _ => Err("Unsupported stamina record layout".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip() {
        let mut seed = 0x13572468u32;
        for n in 0..4096 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let v = n as f32 / 29.0;
            assert_eq!(decode(encode(v, seed), seed), v)
        }
    }
    #[test]
    fn rejects_wrong_stats() {
        let r = ResourceRecord {
            address: 8,
            id: 4,
            seed: 0,
            value: 0.,
            cap: 8.,
        };
        let s = ResourceState {
            address: 1,
            array: 2,
            value: 0.,
            cap: 40.8,
            cached: 40.8,
            records: vec![
                r.clone(),
                ResourceRecord { id: 5, ..r.clone() },
                ResourceRecord {
                    id: 6,
                    cap: 24.8,
                    ..r
                },
            ],
        };
        assert!(validate(&s, 40.8, &[4, 5, 6]).is_ok());
        for bad in [f32::NAN, -1., 9.] {
            let mut t = s.clone();
            t.records[0].value = bad;
            assert!(validate(&t, 40.8, &[4, 5, 6]).is_err())
        }
        assert!(validate(&s, 170., &[1, 2, 3]).is_err());
    }
    #[test]
    fn health_with_extra_record_and_layout_transitions() {
        let mut s = ResourceState {
            address: 1,
            array: 2,
            value: 170.,
            cap: 170.,
            cached: 170.,
            records: [(1, 25.), (2, 24.5), (3, 120.5)]
                .into_iter()
                .map(|(id, cap)| ResourceRecord {
                    address: 8,
                    id,
                    seed: 0,
                    value: cap,
                    cap,
                })
                .collect(),
        };
        assert!(validate_health(&s).is_ok());
        s.records.push(ResourceRecord {
            address: 212,
            id: 10,
            seed: 7,
            value: 30.,
            cap: 50.,
        });
        s.cap = 220.;
        s.value = 200.;
        s.cached = 200.;
        assert!(validate_health(&s).is_ok());
        let mut bad = s.clone();
        bad.records[3].id = 11;
        assert!(validate_health(&bad).is_err());
        let mut bad = s.clone();
        bad.records[3].cap = 60.;
        assert!(validate_health(&bad).is_err());
        let mut bad = s.clone();
        bad.records[3].value = 51.;
        assert!(validate_health(&bad).is_err());
        let mut bad = s.clone();
        bad.cap = 170.;
        assert!(validate_health(&bad).is_err());
        s.records.pop();
        s.cap = 170.;
        s.value = 170.;
        assert!(validate_health(&s).is_ok());
    }
    #[test]
    fn stamina_bonus_is_validated_without_accepting_unknown_records() {
        let mut resource = ResourceState {
            address: 1,
            array: 2,
            value: 40.800003,
            cap: 40.800003,
            cached: 40.800003,
            records: [(4, 8.), (5, 8.), (6, 24.800003)]
                .into_iter()
                .map(|(id, cap)| ResourceRecord {
                    address: 8,
                    id,
                    seed: 0,
                    value: cap,
                    cap,
                })
                .collect(),
        };
        assert!(validate_stamina(&resource).is_ok());
        resource.records.push(ResourceRecord {
            address: 212,
            id: 11,
            seed: 0,
            value: 17.,
            cap: 17.,
        });
        resource.cap = 57.800003;
        resource.value = 57.800003;
        assert!(validate_stamina(&resource).is_ok());
        resource.records[3].id = 10;
        assert!(validate_stamina(&resource).is_err());
        resource.records[3].id = 11;
        resource.records[3].cap = 18.;
        assert!(validate_stamina(&resource).is_err());
    }
    #[test]
    fn full_resource_with_stale_display_still_requires_refresh() {
        let mut state = ResourceState {
            address: 16,
            array: 128,
            value: 170.,
            cap: 170.,
            cached: 85.,
            records: vec![ResourceRecord {
                address: 128,
                id: 1,
                seed: 7,
                value: 170.,
                cap: 170.,
            }],
        };
        assert!(state.needs_refill());
        let before = state.clone();
        state.cached = 170.;
        assert!(!state.needs_refill());
        assert!(state.same_layout(&before));
        state.records[0].seed = 8;
        assert!(!state.same_layout(&before));
    }
}
