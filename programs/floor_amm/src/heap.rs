









#[cfg(all(target_os = "solana", feature = "custom-heap", not(feature = "no-entrypoint")))]
#[global_allocator]
static HEAP: TopFreeBump = TopFreeBump;


pub const HEAP_START: usize = 0x3_0000_0000;
pub const HEAP_LENGTH: usize = 32 * 1024;



pub struct TopFreeBump;

impl TopFreeBump {

    #[inline(always)]
    fn pos_ptr() -> *mut usize {
        HEAP_START as *mut usize
    }
}

unsafe impl core::alloc::GlobalAlloc for TopFreeBump {
    #[inline]
    unsafe fn alloc(&self, layout: core::alloc::Layout) -> *mut u8 {
        let pos_ptr = Self::pos_ptr();
        let mut pos = *pos_ptr;
        if pos == 0 {
            pos = HEAP_START + HEAP_LENGTH;
        }
        pos = pos.saturating_sub(layout.size());
        pos &= !(layout.align().wrapping_sub(1));
        if pos < HEAP_START + core::mem::size_of::<*mut u8>() {
            return core::ptr::null_mut();
        }
        *pos_ptr = pos;
        pos as *mut u8
    }

    #[inline]
    unsafe fn dealloc(&self, ptr: *mut u8, layout: core::alloc::Layout) {
        let pos_ptr = Self::pos_ptr();

        if ptr as usize == *pos_ptr {
            *pos_ptr = (ptr as usize).saturating_add(layout.size());
        }
    }
}
