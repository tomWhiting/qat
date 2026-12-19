//! One event stream for the private runtime directory. FSEvents only wakes
//! the recorder. Paths from the OS never authorise a write or supply bytes.
use super::*;
use std::ffi::{CStr, CString, c_char, c_void};
use std::os::unix::ffi::OsStrExt;
use std::ptr::null_mut;

type Ptr = *mut c_void;
type Sender = Weak<mpsc::SyncSender<Work>>;
type Callback = extern "C" fn(Ptr, Ptr, usize, *const *const c_char, *const u32, *const u64);

#[repr(C)]
struct Context {
    version: isize,
    info: Ptr,
    retain: Ptr,
    release: Ptr,
    describe: Ptr,
}

#[link(name = "CoreServices", kind = "framework")]
unsafe extern "C" {
    fn FSEventStreamCreate(
        allocator: Ptr,
        callback: Callback,
        context: *const Context,
        paths: Ptr,
        since: u64,
        latency: f64,
        flags: u32,
    ) -> Ptr;
    fn FSEventStreamSetDispatchQueue(stream: Ptr, queue: Ptr);
    fn FSEventStreamStart(stream: Ptr) -> u8;
    fn FSEventStreamStop(stream: Ptr);
    fn FSEventStreamInvalidate(stream: Ptr);
    fn FSEventStreamRelease(stream: Ptr);
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringCreateWithFileSystemRepresentation(allocator: Ptr, path: *const c_char) -> Ptr;
    fn CFArrayCreate(allocator: Ptr, values: *const Ptr, count: isize, callbacks: Ptr) -> Ptr;
    fn CFRelease(value: Ptr);
}

unsafe extern "C" {
    fn dispatch_queue_create(label: *const c_char, attr: Ptr) -> Ptr;
    fn dispatch_sync_f(queue: Ptr, context: Ptr, callback: extern "C" fn(Ptr));
    fn dispatch_release(queue: Ptr);
}

extern "C" fn changed(
    _: Ptr,
    info: Ptr,
    count: usize,
    paths: *const *const c_char,
    _flags: *const u32,
    _: *const u64,
) {
    // SAFETY: the shared pointer lives until all callbacks on this serial queue drain.
    let handle = unsafe { &*info.cast::<Sender>() };
    let Some(sender) = handle.upgrade() else {
        return;
    };
    for i in 0..count {
        // SAFETY: without UseCFTypes the callback receives count NUL-terminated paths.
        let bytes = unsafe { CStr::from_ptr(*paths.add(i)).to_bytes() };
        if !bytes.ends_with(b".md") {
            continue;
        }
        let path = Path::new(std::ffi::OsStr::from_bytes(bytes));
        if let Some(root) = path.ancestors().nth(4) {
            let _ = sender.try_send(Work::Edited(root.to_owned()));
        }
    }
}

pub(super) struct Watch {
    path: Ptr,
    paths: Ptr,
    queue: Ptr,
    stream: Ptr,
    started: bool,
    sender: Arc<Sender>,
}

// SAFETY: single owner. Dispatch callbacks use only the shared sender.
// The stream and queue can be stopped and released from the writer thread.
unsafe impl Send for Watch {}

impl Watch {
    pub(super) fn start(dir: &Path, sender: Sender) -> io::Result<Self> {
        let path = CString::new(dir.as_os_str().as_bytes())?;
        let mut watch = Self {
            path: null_mut(),
            paths: null_mut(),
            queue: null_mut(),
            stream: null_mut(),
            started: false,
            sender: Arc::new(sender),
        };
        let failed = || io::Error::other("Cannot observe Touchstone editor saves");
        let context = Context {
            version: 0,
            info: Arc::as_ptr(&watch.sender).cast_mut().cast(),
            retain: null_mut(),
            release: null_mut(),
            describe: null_mut(),
        };
        // SAFETY: pointers remain valid until Drop. CFArray borrows the single CFString.
        // FSEvents copies the context. FileEvents requests individual paths from now on.
        unsafe {
            watch.path = CFStringCreateWithFileSystemRepresentation(null_mut(), path.as_ptr());
            if watch.path.is_null() {
                return Err(failed());
            }
            watch.paths = CFArrayCreate(null_mut(), &watch.path, 1, null_mut());
            if watch.paths.is_null() {
                return Err(failed());
            }
            watch.queue = dispatch_queue_create(c"roost.edits".as_ptr(), null_mut());
            if watch.queue.is_null() {
                return Err(failed());
            }
            watch.stream = FSEventStreamCreate(
                null_mut(),
                changed,
                &context,
                watch.paths,
                u64::MAX,
                0.1,
                0x10,
            );
            if watch.stream.is_null() {
                return Err(failed());
            }
            FSEventStreamSetDispatchQueue(watch.stream, watch.queue);
            watch.started = FSEventStreamStart(watch.stream) != 0;
            if !watch.started {
                return Err(failed());
            }
        }
        Ok(watch)
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        extern "C" fn drained(_: Ptr) {}
        // SAFETY: balance every successful create, including partial startup.
        // No new callbacks after invalidation. Drain before dropping the sender.
        unsafe {
            if self.started {
                FSEventStreamStop(self.stream);
            }
            if !self.stream.is_null() {
                FSEventStreamInvalidate(self.stream);
                dispatch_sync_f(self.queue, null_mut(), drained);
                FSEventStreamRelease(self.stream);
            }
            if !self.queue.is_null() {
                dispatch_release(self.queue);
            }
            if !self.paths.is_null() {
                CFRelease(self.paths);
            }
            if !self.path.is_null() {
                CFRelease(self.path);
            }
        }
    }
}
