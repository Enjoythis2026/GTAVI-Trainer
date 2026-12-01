//! Validate a native stub through its negative-argument-count identity branch.
//! Some stubs put this branch beyond the first 128 bytes of the function.

pub fn identifies(code: &[u8], start: usize, expected: u64) -> bool {
    let Some(prefix) = code.get(start..start.saturating_add(64)) else {
        return false;
    };
    for compare in 0..prefix.len() - 10 {
        if prefix[compare..compare + 4] != [0x83, 0x79, 0x10, 0x00] {
            continue;
        }
        for branch in compare + 4..(compare + 16).min(prefix.len() - 1) {
            let (length, displacement) = if prefix[branch] == 0x78 {
                (2, i64::from(prefix[branch + 1] as i8))
            } else if prefix.get(branch..branch + 2) == Some(&[0x0f, 0x88]) {
                let Some(bytes) = prefix.get(branch + 2..branch + 6) else {
                    return false;
                };
                (6, i64::from(i32::from_le_bytes(bytes.try_into().unwrap())))
            } else {
                continue;
            };
            let target = start as i64 + branch as i64 + length + displacement;
            let Ok(target) = usize::try_from(target) else {
                return false;
            };
            let Some(identity) = code.get(target..target.saturating_add(26)) else {
                return false;
            };
            for offset in 0..16 {
                // MOV r64, imm64 in the ID-return branch.
                if identity[offset] == 0x48 && (0xb8..=0xbf).contains(&identity[offset + 1]) {
                    let hash =
                        u64::from_le_bytes(identity[offset + 2..offset + 10].try_into().unwrap());
                    return hash == expected;
                }
            }
            return false;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: u64 = 0xe5d157829f6b52fe;

    #[test]
    fn follows_short_identity_branch_beyond_the_old_scan_limit() {
        let mut code = vec![0xcc; 192];
        code[6..10].copy_from_slice(&[0x83, 0x79, 0x10, 0]);
        code[13..15].copy_from_slice(&[0x78, 0x6a]);
        code[124..126].copy_from_slice(&[0x48, 0xb9]);
        code[126..134].copy_from_slice(&ID.to_le_bytes());
        assert!(identifies(&code, 0, ID));
        assert!(!identifies(&code, 0, ID + 1));
        assert!(!identifies(&code[..128], 0, ID));
    }

    #[test]
    fn validates_near_branches_and_rejects_unrelated_literals() {
        let mut code = vec![0xcc; 400];
        code[0..4].copy_from_slice(&[0x83, 0x79, 0x10, 0]);
        code[4..6].copy_from_slice(&[0x0f, 0x88]);
        code[6..10].copy_from_slice(&290i32.to_le_bytes());
        code[300..302].copy_from_slice(&[0x48, 0xb8]);
        code[302..310].copy_from_slice(&ID.to_le_bytes());
        assert!(identifies(&code, 0, ID));
        code[6..10].copy_from_slice(&(-100i32).to_le_bytes());
        assert!(!identifies(&code, 0, ID));
        code[0] = 0x90;
        code[40..48].copy_from_slice(&ID.to_le_bytes());
        assert!(!identifies(&code, 0, ID));
        assert!(!identifies(&code, usize::MAX, ID));
    }
}
