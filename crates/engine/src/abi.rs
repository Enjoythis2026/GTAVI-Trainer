use gtavi_core::{
    Result,
    model::{Entity, Position},
};
#[derive(Clone, Copy)]
pub struct Argument {
    slots: [u64; 2],
    count: usize,
}

macro_rules! scalar {
    ($($value_type:ty),* $(,)?) => {
        $(
            impl From<$value_type> for Argument {
                fn from(value: $value_type) -> Self {
                    let mut slots = [0u64; 2];
                    // Native arguments occupy one eight-byte slot; zero the unused bytes.
                    unsafe {
                        std::ptr::copy_nonoverlapping(
                            (&value as *const $value_type).cast::<u8>(),
                            slots.as_mut_ptr().cast(),
                            std::mem::size_of::<$value_type>(),
                        );
                    }
                    Self { slots, count: 1 }
                }
            }
        )*
    };
}
scalar!(u64, i64, u32, i32, f32, usize);
impl From<bool> for Argument {
    fn from(value: bool) -> Self {
        Self::from(value as u32)
    }
}

impl From<Entity> for Argument {
    fn from(value: Entity) -> Self {
        Self {
            slots: [value.low, value.high],
            count: 2,
        }
    }
}

impl From<Position> for Argument {
    fn from(value: Position) -> Self {
        Self {
            slots: unsafe { std::mem::transmute::<Position, [u64; 2]>(value) },
            count: 2,
        }
    }
}
impl<T> From<*mut T> for Argument {
    fn from(value: *mut T) -> Self {
        Self::from(value as usize)
    }
}
impl<T> From<*const T> for Argument {
    fn from(value: *const T) -> Self {
        Self::from(value as usize)
    }
}

#[repr(C, align(16))]
pub struct NativeFrame {
    arguments: *mut u64,
    result: *mut u64,
    count: i32,
    reserved: u32,
    alignment_padding: [u8; 8],
    slots: [u64; 32],
    output: [u64; 4],
}

impl NativeFrame {
    pub fn new(args: &[Argument]) -> Result<Self> {
        let mut frame = Self {
            arguments: std::ptr::null_mut(),
            result: std::ptr::null_mut(),
            count: 0,
            reserved: 0,
            alignment_padding: [0; 8],
            slots: [0; 32],
            output: [0; 4],
        };
        for arg in args {
            let start = frame.count as usize;
            if start + arg.count > 32 {
                return Err("Native argument frame overflow".into());
            }
            frame.slots[start..start + arg.count].copy_from_slice(&arg.slots[..arg.count]);
            frame.count += arg.count as i32;
        }
        Ok(frame)
    }

    pub unsafe fn invoke<T: Copy + Default>(&mut self, address: usize) -> Result<T> {
        if std::mem::size_of::<T>() > 32 {
            return Err("Native result too large".into());
        }
        self.arguments = self.slots.as_mut_ptr();
        self.result = self.output.as_mut_ptr();
        let handler: unsafe extern "C" fn(*mut NativeFrame) =
            unsafe { std::mem::transmute(address) };
        unsafe {
            handler(self);
            Ok(std::ptr::read_unaligned(self.output.as_ptr().cast()))
        }
    }
}

#[macro_export]
macro_rules! invoke {
    ($api:expr, $hash:expr, $result:ty $(, $argument:expr)* $(,)?) => {
        $api.call::<$result>($hash, &[$($crate::abi::Argument::from($argument)),*])
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frame_layout() {
        assert_eq!(std::mem::offset_of!(NativeFrame, count), 16);
        assert_eq!(std::mem::offset_of!(NativeFrame, slots), 32);
        assert_eq!(std::mem::offset_of!(NativeFrame, output), 288);
        let f = NativeFrame::new(&[Entity { low: 1, high: 2 }.into(), 3u32.into()]).unwrap();
        assert_eq!(f.count, 3);
        assert_eq!(f.slots[..3], [1, 2, 3]);
        assert!(NativeFrame::new(&vec![Entity::default().into(); 17]).is_err());
    }
}
