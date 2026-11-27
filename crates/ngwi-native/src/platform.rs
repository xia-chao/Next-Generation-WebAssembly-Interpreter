/*!
用户授权的唯一原生边界：固定 ABI、线程私有 MAP_JIT、不可变发布与借用期间的代码存活。
*/
pub(crate) mod boundary {
    use crate::{
        types::{Context, Image},
        NativeError,
    };
    use std::{ffi::c_void, ptr::NonNull, thread::ThreadId};

    #[cfg(all(target_os = "macos", target_arch = "aarch64", target_endian = "little"))]
    unsafe extern "C" {
        fn mmap(
            address: *mut c_void,
            length: usize,
            protection: i32,
            flags: i32,
            fd: i32,
            offset: i64,
        ) -> *mut c_void;
        fn munmap(address: *mut c_void, length: usize) -> i32;
        fn getpagesize() -> i32;
        fn pthread_jit_write_protect_supported_np() -> i32;
        fn pthread_jit_write_protect_np(enabled: i32);
        fn sys_icache_invalidate(address: *mut c_void, length: usize);
    }

    pub(crate) struct Memory {
        pointer: Option<NonNull<c_void>>,
        length: usize,
        owner: ThreadId,
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64", target_endian = "little"))]
    struct WriteWindow;

    #[cfg(all(target_os = "macos", target_arch = "aarch64", target_endian = "little"))]
    impl Drop for WriteWindow {
        fn drop(&mut self) {
            /*
            同一线程退出写窗口时总恢复执行保护，窗口内部不分配、不调用宿主、不执行 JIT。
            */
            unsafe {
                pthread_jit_write_protect_np(1);
            }
        }
    }

    impl Memory {
        pub fn mapping_granularity() -> Result<usize, NativeError> {
            #[cfg(not(all(
                target_os = "macos",
                target_arch = "aarch64",
                target_endian = "little"
            )))]
            {
                Err(NativeError::Unavailable)
            }
            #[cfg(all(target_os = "macos", target_arch = "aarch64", target_endian = "little"))]
            {
                /*
                系统查询不接收指针或修改进程状态；返回的固定页粒度供发布前预算取整。
                */
                let (supported, page) =
                    unsafe { (pthread_jit_write_protect_supported_np(), getpagesize()) };
                if supported == 0 {
                    return Err(NativeError::Unavailable);
                }
                let page = usize::try_from(page).map_err(|_| NativeError::Program("page size"))?;
                if page == 0 {
                    return Err(NativeError::Program("zero page size"));
                }
                Ok(page)
            }
        }
        pub fn publish(image: Image) -> Result<Self, NativeError> {
            #[cfg(not(all(
                target_os = "macos",
                target_arch = "aarch64",
                target_endian = "little"
            )))]
            {
                let _ = image;
                Err(NativeError::Unavailable)
            }
            #[cfg(all(target_os = "macos", target_arch = "aarch64", target_endian = "little"))]
            {
                let bytes = image
                    .words
                    .len()
                    .checked_mul(4)
                    .ok_or(NativeError::Budget)?;
                if bytes == 0 {
                    return Err(NativeError::Program("empty image"));
                }
                /*
                API 不接触用户地址；本候选仅用于没有 jit-write-allowlist 的本地进程，
                支持探测不代替 entitlement 授权，mmap 失败不改变签名或降低保护。
                */
                let page = Self::mapping_granularity()?;
                let length = bytes.checked_add(page - 1).ok_or(NativeError::Budget)? / page * page;
                /*
                只映射独占匿名区域；常量取自当前 macOS SDK，失败指针不被解引用。
                MAP_JIT 页的线程写/执行权限由下面的写保护 API 控制。
                */
                let raw = unsafe {
                    mmap(
                        std::ptr::null_mut(),
                        length,
                        1 | 2 | 4,
                        0x2 | 0x1000 | 0x800,
                        -1,
                        0,
                    )
                };
                if raw.addr() == usize::MAX {
                    return Err(std::io::Error::last_os_error().into());
                }
                let Some(pointer) = NonNull::new(raw) else {
                    /*
                    即使系统允许零地址映射，也不把它当作可调用入口，释放成功映射后拒绝。
                    */
                    if unsafe { munmap(raw, length) } != 0 {
                        return Err(std::io::Error::last_os_error().into());
                    }
                    return Err(NativeError::Program("null mapping"));
                };
                let memory = Self {
                    pointer: Some(pointer),
                    length,
                    owner: std::thread::current().id(),
                };
                /*
                编译器的私有 Image 不能由外部字节伪造；目标区域长于复制范围、与源不重叠。
                u32 按本机小端编码复制，AArch64 指令对齐由 mmap 与四字节长度保证。
                */
                unsafe {
                    pthread_jit_write_protect_np(0);
                    let window = WriteWindow;
                    std::ptr::copy_nonoverlapping(
                        image.words.as_ptr().cast::<u8>(),
                        raw.cast::<u8>(),
                        bytes,
                    );
                    drop(window);
                    sys_icache_invalidate(raw, bytes);
                }
                Ok(memory)
            }
        }
        pub fn mapped_bytes(&self) -> usize {
            self.length
        }
        pub fn invoke(&self, context: &mut Context) -> Result<(), NativeError> {
            if self.owner != std::thread::current().id() {
                return Err(NativeError::Program("owner thread"));
            }
            #[cfg(not(all(
                target_os = "macos",
                target_arch = "aarch64",
                target_endian = "little"
            )))]
            {
                let _ = context;
                Err(NativeError::Unavailable)
            }
            #[cfg(all(target_os = "macos", target_arch = "aarch64", target_endian = "little"))]
            {
                let pointer = self.pointer.ok_or(NativeError::Program("released code"))?;
                /*
                入口仅来自受限生成器，使用 x0 指向 C 布局上下文，不修改 SP/LR/保留寄存器。
                上下文与所有槽位在调用期间独占且存活，代码拥有者借用期间不会释放或改写。
                */
                unsafe {
                    let entry: unsafe extern "C" fn(*mut Context) =
                        std::mem::transmute(pointer.as_ptr());
                    entry(context);
                }
                Ok(())
            }
        }
        fn release(&mut self) -> Result<(), NativeError> {
            let Some(pointer) = self.pointer else {
                return Ok(());
            };
            if self.owner != std::thread::current().id() {
                return Err(NativeError::Program("release thread"));
            }
            #[cfg(all(target_os = "macos", target_arch = "aarch64", target_endian = "little"))]
            {
                /*
                同步调用已经返回，借用规则排除活跃调用；以原始基址与完整映射长度释放一次。
                */
                if unsafe { munmap(pointer.as_ptr(), self.length) } != 0 {
                    return Err(std::io::Error::last_os_error().into());
                }
                self.pointer = None;
                Ok(())
            }
            #[cfg(not(all(
                target_os = "macos",
                target_arch = "aarch64",
                target_endian = "little"
            )))]
            {
                let _ = pointer;
                Err(NativeError::Unavailable)
            }
        }
        pub fn close(mut self) -> Result<(), NativeError> {
            self.release()
        }
    }
    impl Drop for Memory {
        fn drop(&mut self) {
            /*
            调用方用 close 获得释放错误；Drop 只兜底且不 panic，失败时可能泄漏映射。
            */
            let _ = self.release();
        }
    }
}

pub(crate) use boundary::Memory;
