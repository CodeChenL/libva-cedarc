//! Private CedarC namespaces and their C driver entry points.

use crate::cedar_decoder_abi as abi;
#[path = "stream_loader_checks.rs"]
mod checks;

use self::abi::*;
use self::checks::{canonical, errno, platform_library, CAllocation};
use core::cell::UnsafeCell;
use core::ffi::{c_int, c_void, CStr};
use core::mem::MaybeUninit;
use core::ptr::{self, null, null_mut, NonNull};
use std::ffi::{CString, OsStr};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::sync::OnceLock;

// The strings of every entry in this immutable table have static storage.
unsafe impl Sync for cc_stream_codec_caps {}

const CODEC_COUNT: usize = CC_CODEC_COUNT as usize;
const _: () = assert!(CODEC_COUNT == 8);
const fn caps(
    name: &'static CStr,
    plugin: &'static CStr,
    cedar_format: EVIDEOCODECFORMAT,
    status: cc_stream_codec_status,
    fbm_output: cc_stream_fbm_output,
    note: &'static CStr,
) -> cc_stream_codec_caps {
    cc_stream_codec_caps {
        name: name.as_ptr(),
        plugin: plugin.as_ptr(),
        cedar_format,
        status,
        fbm_output,
        device_note: note.as_ptr(),
    }
}

static CODECS: [cc_stream_codec_caps; CODEC_COUNT] = {
    let mut entries = [caps(
        c"h263",
        c"libawmpeg4h263.so",
        VIDEO_CODEC_FORMAT_H263,
        CC_STREAM_CODEC_ID_ONLY,
        CC_STREAM_FBM_OUTPUT_UNKNOWN,
        c"Confirmed registration ID 0x10b; no configured runtime lane.",
    ); CODEC_COUNT];
    entries[CC_CODEC_H264 as usize] = caps(
        c"h264",
        c"libawh264.so",
        VIDEO_CODEC_FORMAT_H264,
        CC_STREAM_CODEC_H264_ANCHOR,
        CC_STREAM_FBM_SINGLE_PATH,
        c"Existing Cedar VE path; keep H264's single-output configuration.",
    );
    entries[CC_CODEC_H265 as usize] = caps(
        c"h265",
        c"libawh265.so",
        VIDEO_CODEC_FORMAT_H265,
        CC_STREAM_CODEC_CANDIDATE,
        CC_STREAM_FBM_SECONDARY_EXISTS,
        c"Matched SDK closure only; require single FBM output.",
    );
    entries[CC_CODEC_MPEG2 as usize] = caps(
        c"mpeg2",
        c"libawmpeg2.so",
        VIDEO_CODEC_FORMAT_MPEG2,
        CC_STREAM_CODEC_CANDIDATE,
        CC_STREAM_FBM_OUTPUT_UNKNOWN,
        c"VE and FBM linked; active device and secondary behavior not verified.",
    );
    entries[CC_CODEC_JPEG as usize] = caps(
        c"jpeg",
        c"libawmjpeg.so",
        VIDEO_CODEC_FORMAT_MJPEG,
        CC_STREAM_CODEC_CANDIDATE,
        CC_STREAM_FBM_OUTPUT_UNKNOWN,
        c"Base MJPEG plugin, not mjpegplus; device and secondary behavior not verified.",
    );
    entries[CC_CODEC_VP8 as usize] = caps(
        c"vp8",
        c"libawvp8.so",
        VIDEO_CODEC_FORMAT_VP8,
        CC_STREAM_CODEC_CANDIDATE,
        CC_STREAM_FBM_OUTPUT_UNKNOWN,
        c"VE and FBM linked; active device and secondary behavior not verified.",
    );
    entries[CC_CODEC_VP9 as usize] = caps(
        c"vp9",
        c"libawvp9HwAL.so",
        VIDEO_CODEC_FORMAT_VP9,
        CC_STREAM_CODEC_CANDIDATE,
        CC_STREAM_FBM_OUTPUT_UNKNOWN,
        c"SDK VE also knows googlevp9_dev; device selection and secondary behavior unverified.",
    );
    // OMX MPEG4 and MOV mp4v use XVID; 0x104 takes the H263 slice path.
    entries[CC_CODEC_MPEG4 as usize] = caps(
        c"mpeg4",
        MPEG4_PLUGIN,
        VIDEO_CODEC_FORMAT_XVID,
        CC_STREAM_CODEC_CANDIDATE,
        CC_STREAM_FBM_SECONDARY_EXISTS,
        c"MPEG4 Simple I/P VE path; FBM reference lifecycle and separate secondary branch.",
    );
    entries
};

// The state is private to LOAD_LOCK. API entries are stored separately: C
// callers keep the published addresses and never need the lock to read them.
struct Loader {
    lock: UnsafeCell<MaybeUninit<pthread_mutex_t>>,
    init: OnceLock<c_int>,
    state: UnsafeCell<State>,
    api: [UnsafeCell<MaybeUninit<cc_stream_codec_api>>; CODEC_COUNT],
}
// SAFETY: the mutex is initialized once in place, all state/slot access before
// publication is under that mutex, and each published API is immutable.
unsafe impl Sync for Loader {}

struct State {
    roots: [Option<Handle>; CODEC_COUNT],
    hevc: Option<(CAllocation, CAllocation)>, // canonical SDK dir, original anchor pathname
    mpeg4_asp: Option<bool>,
    jpeg_iova: Option<bool>,
}

static LOAD_LOCK: Loader = Loader {
    lock: UnsafeCell::new(MaybeUninit::uninit()),
    init: OnceLock::new(),
    state: UnsafeCell::new(State {
        roots: [const { None }; CODEC_COUNT],
        hevc: None,
        mpeg4_asp: None,
        jpeg_iova: None,
    }),
    api: [const { UnsafeCell::new(MaybeUninit::uninit()) }; CODEC_COUNT],
};

struct Guard;
impl Guard {
    fn lock() -> Result<Self, c_int> {
        let lock = LOAD_LOCK.lock.get().cast();
        let status = *LOAD_LOCK
            .init
            .get_or_init(|| unsafe { pthread_mutex_init(lock, null()) });
        if status != 0 {
            return Err(-status);
        }
        let status = unsafe { pthread_mutex_lock(lock) };
        if status == 0 {
            Ok(Self)
        } else {
            Err(-status)
        }
    }

    fn state(&mut self) -> &mut State {
        // SAFETY: the live, uniquely borrowed guard owns the mutex.
        unsafe { &mut *LOAD_LOCK.state.get() }
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        unsafe { pthread_mutex_unlock(LOAD_LOCK.lock.get().cast()) };
    }
}

struct Handle(NonNull<c_void>);
impl Handle {
    fn open(ns: Lmid_t, path: &CStr, flags: c_int) -> Option<Self> {
        NonNull::new(unsafe { dlmopen(ns, path.as_ptr(), flags) }).map(Self)
    }
    fn raw(&self) -> *mut c_void {
        self.0.as_ptr()
    }
    fn map(&self) -> Option<NonNull<link_map>> {
        let mut map: *mut link_map = null_mut();
        (unsafe {
            dlinfo(
                self.raw(),
                RTLD_DI_LINKMAP as c_int,
                ptr::from_mut(&mut map).cast(),
            )
        } == 0)
            .then(|| NonNull::new(map))
            .flatten()
    }
    fn namespace(&self) -> Option<Lmid_t> {
        let mut ns = 0;
        (unsafe {
            dlinfo(
                self.raw(),
                RTLD_DI_LMID as c_int,
                ptr::from_mut(&mut ns).cast(),
            )
        } == 0)
        .then_some(ns)
    }

    fn mapped_file(&self) -> Option<CAllocation> {
        canonical(unsafe { map_path(self.map()?.as_ptr()) }?).ok()
    }

    fn expected_library(&self, ns: Lmid_t, name: &CStr) -> Option<()> {
        if self.namespace()? != ns {
            return None;
        }
        let path = self.mapped_file()?;
        checks::with_soname(path.as_cstr(), |soname| soname == Some(name))?.then_some(())
    }

    // dlsym(handle) also searches dependencies: registration and hook symbols
    // must belong to the exact object named by the caller.
    fn owned_symbol(&self, name: &CStr) -> Option<NonNull<c_void>> {
        let symbol = NonNull::new(unsafe { dlsym(self.raw(), name.as_ptr()) })?;
        let owner = self.map()?;
        let mut symbol_owner: *mut c_void = null_mut();
        let mut info = MaybeUninit::<Dl_info>::uninit();
        if unsafe {
            dladdr1(
                symbol.as_ptr(),
                info.as_mut_ptr(),
                &mut symbol_owner,
                RTLD_DL_LINKMAP as c_int,
            )
        } != 0
            && symbol_owner == owner.as_ptr().cast()
        {
            Some(symbol)
        } else {
            None
        }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { dlclose(self.raw()) };
    }
}

const OPEN_FLAGS: c_int = (RTLD_NOW | RTLD_LOCAL) as c_int;
const NOLOAD: c_int = OPEN_FLAGS | RTLD_NOLOAD as c_int;
const MPEG4_PLUGIN: &CStr = c"libawmpeg4normal.so";
const MPEG4_HELPER: &CStr = c"libawmpeg4base.so";

fn basename(path: &CStr) -> &[u8] {
    let bytes = path.to_bytes();
    bytes.rsplit(|&b| b == b'/').next().unwrap_or(bytes)
}

// Only use with objects pinned by a live handle and under the loader lock.
unsafe fn map_path<'a>(map: *mut link_map) -> Option<&'a CStr> {
    let path = unsafe { (*map).l_name };
    (!path.is_null()).then(|| unsafe { CStr::from_ptr(path) })
}

fn verify_namespace(root: &Handle, dir: &CStr) -> Option<()> {
    let root = root.map()?.as_ptr();
    if !unsafe { (*root).l_prev }.is_null() {
        return None;
    }
    let mut map = unsafe { (*root).l_next };
    let mut libs = 0;
    while !map.is_null() {
        let path = unsafe { map_path(map) }?;
        let name = basename(path);
        if let Some(lib) = checks::hevc_lib_index(name) {
            if libs & (1 << lib) != 0 || checks::hevc_file_path(dir, lib)?.as_cstr() != path {
                return None;
            }
            libs |= 1 << lib;
        } else if !platform_library(name) {
            return None;
        }
        map = unsafe { (*map).l_next };
    }
    (libs == checks::HEVC_LIB_MASK).then_some(())
}

fn single_plugin(anchor: &Handle, codec: cc_codec_id, expected: &CStr) -> Option<()> {
    let mut map = anchor.map()?.as_ptr();
    unsafe {
        while !(*map).l_prev.is_null() {
            map = (*map).l_prev;
        }
    }
    let (mut count, mut helpers) = (0, 0);
    while !map.is_null() {
        let name = basename(unsafe { map_path(map) }?);
        if name.starts_with(b"libaw") {
            if codec == CC_CODEC_MPEG4 && name == MPEG4_HELPER.to_bytes() {
                // The common VE helper is allowed but must not register a plugin.
                helpers += 1;
            } else {
                if name != expected.to_bytes() {
                    return None;
                }
                count += 1;
            }
        }
        map = unsafe { (*map).l_next };
    }
    if count != 1 || (codec == CC_CODEC_MPEG4 && helpers != 1) {
        return None;
    }
    Some(())
}

const MPEG4_ASP_LIBS: [&CStr; 5] = [
    MPEG4_PLUGIN,
    MPEG4_HELPER,
    c"libfbm.so",
    c"libvdecoder.so",
    c"libvideoengine.so",
];
const JPEG_IOVA_LIBS: [&CStr; 8] = [
    c"libawmjpeg.so",
    c"libvdecoder.so",
    c"libvideoengine.so",
    c"libcdc_base.so",
    c"libVE.so",
    c"libMemAdapter.so",
    c"libsbm.so",
    c"libfbm.so",
];

#[no_mangle]
pub extern "C" fn cc_legacy_decode_abi_ready() -> c_int {
    let ns = LM_ID_BASE as Lmid_t;
    [
        (c"libvdecoder.so", c"InitializeVideoDecoder"),
        (c"libfbm.so", c"FbmRequestPicture"),
        (c"libvideoengine.so", c"AddVDPlugin"),
    ]
    .into_iter()
    .all(|(name, symbol)| {
        // Verify the resolved legacy definitions, not the caller's PLT stubs.
        let expected = || {
            let library = Handle::open(ns, name, NOLOAD)?;
            library.expected_library(ns, name)?;
            library.owned_symbol(symbol)
        };
        expected().is_some_and(|owned| {
            owned.as_ptr() == unsafe { dlsym(null_mut(), symbol.as_ptr()) }
        })
    }) as c_int
}

// POSIX dlsym returns a data pointer. Keep the nullable function signature
// from the target bindings or the explicitly typed private callback.
macro_rules! resolve {
    ($handle:expr, $name:literal) => {
        unsafe {
            core::mem::transmute::<*mut c_void, Option<_>>($handle.owned_symbol($name)?.as_ptr())
        }
    };
}

fn bind_vp8(root: &Handle, plugin: &Handle) -> Option<()> {
    let bind: cc_fbm_bind_vp8_fn = resolve!(root, c"cc_fbm_bind_vp8_v1");
    let isr: cc_vp8_isr_fn = resolve!(plugin, c"vp8_ve_isr");
    root.owned_symbol(c"vp8_ve_isr")?;
    unsafe { bind?(isr) };
    Some(())
}

#[cfg(feature = "runtime-loader-wakeup")]
fn bind_sbm_wakeup(root: &Handle, ns: Lmid_t) -> Option<()> {
    let sbm = Handle::open(ns, c"libsbm.so", NOLOAD)?;
    let real = sbm.owned_symbol(c"addFramePic")?;
    let wrap = root.owned_symbol(c"addFramePic")?;
    let bind: cc_sbm_wakeup_bind_fn = resolve!(root, c"cc_sbm_wakeup_bind");
    if sbm.namespace()? != ns || real == wrap {
        return None;
    }
    let real: cc_sbm_add_fn = unsafe { core::mem::transmute(real.as_ptr()) };
    (unsafe {
        bind?(
            real,
            Some(cc_sbm_wakeup_snapshot),
            Some(cc_sbm_wakeup_complete),
        )
    } == 0)
        .then_some(())
}

fn resolve_and_register(
    codec: cc_codec_id,
    caps: &'static cc_stream_codec_caps,
    root: &Handle,
    hevc_dir: Option<&CStr>,
) -> Option<cc_stream_codec_api> {
    let ns = root.namespace()?;
    if ns == LM_ID_BASE as Lmid_t {
        return None;
    }
    let plugin_name = unsafe { CStr::from_ptr(caps.plugin) };
    single_plugin(root, codec, plugin_name)?;
    if let Some(dir) = hevc_dir {
        verify_namespace(root, dir)?;
    }

    // Attempt all four NOLOAD operations, then unwind in the original order:
    // engine, fbm, plugin, decoder, and finally root on failure.
    let decoder = Handle::open(ns, c"libvdecoder.so", NOLOAD);
    let plugin = Handle::open(ns, plugin_name, NOLOAD);
    let fbm = Handle::open(ns, c"libfbm.so", NOLOAD);
    let engine = Handle::open(ns, c"libvideoengine.so", NOLOAD);
    let (decoder, plugin, fbm, engine) = (
        decoder.as_ref()?,
        plugin.as_ref()?,
        fbm.as_ref()?,
        engine.as_ref()?,
    );
    for (library, name) in [
        (decoder, c"libvdecoder.so"),
        (plugin, plugin_name),
        (fbm, c"libfbm.so"),
        (engine, c"libvideoengine.so"),
    ] {
        library.expected_library(ns, name)?;
    }
    let api = cc_stream_codec_api {
        caps,
        create: resolve!(decoder, c"CreateVideoDecoder"),
        init: resolve!(decoder, c"InitializeVideoDecoder"),
        destroy: resolve!(decoder, c"DestroyVideoDecoder"),
        reset: resolve!(decoder, c"ResetVideoDecoder"),
        request: resolve!(decoder, c"RequestVideoStreamBuffer"),
        submit: resolve!(decoder, c"SubmitVideoStreamData"),
        decode: resolve!(decoder, c"DecodeVideoStream"),
        get_picture: resolve!(decoder, c"RequestPicture"),
        put_picture: resolve!(decoder, c"ReturnPicture"),
        scope: resolve!(root, c"cc_fbm_scope"),
    };
    let bind: cc_fbm_bind_fn = resolve!(root, c"cc_fbm_bind");
    let init_plugin: Option<unsafe extern "C" fn()> = resolve!(plugin, c"CedarPluginVDInit");
    let original = cc_fbm_original {
        request: resolve!(fbm, c"FbmRequestBuffer"),
        returned: resolve!(fbm, c"FbmReturnBuffer"),
        destroy: resolve!(fbm, c"FbmDestroy"),
    };
    engine.owned_symbol(c"AddVDPlugin")?;
    root.owned_symbol(c"FbmRequestBuffer")?;
    root.owned_symbol(c"FbmReturnBuffer")?;
    root.owned_symbol(c"FbmDestroy")?;
    if codec == CC_CODEC_MPEG4 {
        let helper = Handle::open(ns, MPEG4_HELPER, NOLOAD)?;
        helper.expected_library(ns, MPEG4_HELPER)?;
        if helper.owned_symbol(c"CedarPluginVDInit").is_some() {
            return None;
        }
    }
    if codec == CC_CODEC_VP8 {
        bind_vp8(root, plugin)?;
    }
    unsafe { bind?(&original) };
    #[cfg(feature = "runtime-loader-wakeup")]
    if hevc_dir.is_some() {
        bind_sbm_wakeup(root, ns)?;
    }
    unsafe { init_plugin?() };
    Some(api)
}

#[no_mangle]
pub extern "C" fn cc_stream_codec_caps(codec: cc_codec_id) -> *const cc_stream_codec_caps {
    CODECS.get(codec as usize).map_or(null(), ptr::from_ref)
}

// As in the C loader, environment strings and the trusted directories must
// not be changed concurrently by the caller.
unsafe fn env_path(name: &CStr) -> Option<&CStr> {
    let path = unsafe { getenv(name.as_ptr()) };
    (!path.is_null()).then(|| unsafe { CStr::from_ptr(path) })
}

fn stream_libdir() -> Result<CString, c_int> {
    if let Some(path) = unsafe { env_path(c"CC_CEDAR_STREAM_LIBDIR") } {
        return if path.to_bytes().starts_with(b"/") {
            Ok(path.to_owned())
        } else {
            Err(-(ENOENT as c_int))
        };
    }

    // Use a private function address so dladdr identifies this driver, not an
    // interposed public symbol. Reject relative loader names before realpath:
    // the current working directory need not be where the driver was loaded.
    let mut info = MaybeUninit::<Dl_info>::uninit();
    if unsafe { dladdr(stream_libdir as *const c_void, info.as_mut_ptr()) } == 0 {
        return Err(-(ENOENT as c_int));
    }
    let filename = unsafe { info.assume_init().dli_fname };
    if filename.is_null() {
        return Err(-(ENOENT as c_int));
    }
    let filename = unsafe { CStr::from_ptr(filename) };
    if !filename.to_bytes().starts_with(b"/") {
        return Err(-(ENOENT as c_int));
    }
    let driver = canonical(filename)?;
    let path = Path::new(OsStr::from_bytes(driver.as_cstr().to_bytes()));
    let parent = path.parent().ok_or(-(ENOENT as c_int))?;
    CString::new(parent.as_os_str().as_bytes()).map_err(|_| -(EINVAL as c_int))
}

fn hevc_runtime_dir() -> Result<CAllocation, c_int> {
    let packaged = checks::HEVC_PACKAGED_RUNTIME_DIR;
    let wakeup = cfg!(feature = "runtime-loader-wakeup");
    let requested = match unsafe { env_path(c"CC_CEDAR_HEVC_RUNTIME_DIR") } {
        Some(path) if path.to_bytes().starts_with(b"/") => path,
        None if !wakeup => packaged,
        _ => return Err(-(ENOTSUP as c_int)),
    };
    // Treat redundant separators and `.` the same as a direct request for P.
    // A packaged directory symlink must not silently select private-SDK mode.
    let wants_packaged = Path::new(OsStr::from_bytes(requested.to_bytes()))
        == Path::new(OsStr::from_bytes(packaged.to_bytes()));
    let path = canonical(requested)?;
    let dir = path.as_cstr();
    if wants_packaged != (dir == packaged)
        || (wakeup && wants_packaged)
        || dir.to_bytes().len() <= 1
        || !dir
            .to_bytes()
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || b"_./+-".contains(b))
    {
        return Err(-(EINVAL as c_int));
    }
    Ok(path)
}

fn anchor_path(
    dir: &CStr,
    caps: &cc_stream_codec_caps,
    codec: cc_codec_id,
) -> Result<CAllocation, c_int> {
    let hevc = codec == CC_CODEC_H265;
    let suffix = if !hevc {
        c""
    } else if cfg!(feature = "runtime-loader-wakeup") {
        c"-matched-wakeup"
    } else {
        c"-matched"
    };
    let mut path = null_mut();
    let status = unsafe {
        asprintf(
            &mut path,
            c"%s/libcedarc_va_fbm-%s%s.so".as_ptr(),
            dir.as_ptr(),
            caps.name,
            suffix.as_ptr(),
        )
    };
    if status < 0 {
        return Err(-(ENOMEM as c_int));
    }
    let path = CAllocation::new(path).ok_or(-(ENOMEM as c_int))?;
    // Only ENOENT on the new H264 anchor may select the old spelling.
    if codec == CC_CODEC_H264
        && unsafe { access(path.as_cstr().as_ptr(), 0) } < 0
        && errno() == ENOENT as c_int
    {
        drop(path);
        let mut old = null_mut();
        if unsafe { asprintf(&mut old, c"%s/libcedarc_va_fbm.so".as_ptr(), dir.as_ptr()) } < 0 {
            return Err(-(ENOMEM as c_int));
        }
        CAllocation::new(old).ok_or(-(ENOMEM as c_int))
    } else {
        Ok(path)
    }
}

fn load_codec(codec: cc_codec_id) -> Result<*const cc_stream_codec_api, c_int> {
    let index = codec as usize;
    let caps = CODECS
        .get(index)
        .filter(|c| c.status != CC_STREAM_CODEC_ID_ONLY)
        .ok_or(-(ENOTSUP as c_int))?;
    let mut hevc_dir = (codec == CC_CODEC_H265)
        .then(hevc_runtime_dir)
        .transpose()?;
    // Drop allocated strings only after unlocking, as in the C entry.
    let mut path = None;
    let mut guard = Guard::lock()?;
    let state = guard.state();
    if hevc_dir.is_some() || state.roots[index].is_none() {
        let dir = stream_libdir()?;
        let pathname = path.insert(anchor_path(&dir, caps, codec)?).as_cstr();
        let sdk = hevc_dir.as_ref().map(CAllocation::as_cstr);
        if state.roots[index].is_none() {
            if let Some(dir) = sdk {
                if !checks::verify_anchor(pathname, dir) || !checks::verify_hevc_runtime_files(dir)
                {
                    return Err(-(ELIBBAD as c_int));
                }
            }
            let root = Handle::open(LM_ID_NEWLM as Lmid_t, pathname, OPEN_FLAGS)
                .ok_or(-(ELIBACC as c_int))?;
            let api = resolve_and_register(codec, caps, &root, sdk).ok_or(-(ELIBBAD as c_int))?;
            // SAFETY: first publication under the lock. Slots and retained
            // roots are never overwritten, closed, or moved after publication.
            unsafe { (*LOAD_LOCK.api[index].get()).write(api) };
            state.roots[index] = Some(root);
            if let Some(dir) = hevc_dir.take() {
                state.hevc = Some((dir, path.take().expect("successful load has a pathname")));
            }
        } else if let Some(sdk) = sdk {
            let (prior_dir, prior_path) = state.hevc.as_ref().ok_or(-(EBUSY as c_int))?;
            if sdk != prior_dir.as_cstr() || pathname != prior_path.as_cstr() {
                return Err(-(EBUSY as c_int));
            }
        }
    }
    Ok(LOAD_LOCK.api[index].get().cast())
}

#[no_mangle]
pub unsafe extern "C" fn cc_stream_codec_load(
    codec: cc_codec_id,
    out: *mut *const cc_stream_codec_api,
) -> c_int {
    if out.is_null() {
        return -(EINVAL as c_int);
    }
    unsafe { out.write(null()) };
    match load_codec(codec) {
        Ok(api) => {
            unsafe { out.write(api) };
            0
        }
        Err(rc) => rc,
    }
}

#[no_mangle]
pub extern "C" fn hevc_matched_runtime_ready() -> c_int {
    load_codec(CC_CODEC_H265).is_ok() as c_int
}

#[cfg(feature = "driver")]
pub(crate) type FbmCount = unsafe extern "C" fn(*mut c_void) -> c_int;

#[cfg(feature = "driver")]
pub(crate) fn fbm_counts(
    codec: cc_codec_id,
    api: *const cc_stream_codec_api,
) -> Option<[FbmCount; 3]> {
    let index = codec as usize;
    let mut guard = Guard::lock().ok()?;
    let state = guard.state();
    state.roots.get(index)?.as_ref()?;
    if api != LOAD_LOCK.api[index].get().cast() {
        return None;
    }
    let ns = state.roots[index].as_ref()?.namespace()?;
    let fbm = Handle::open(ns, c"libfbm.so", NOLOAD)?;
    fbm.expected_library(ns, c"libfbm.so")?;
    // The registered root keeps this verified dependency loaded.
    Some([
        resolve!(fbm, c"FbmGetDecoderHoldingBufferNum")?,
        resolve!(fbm, c"FbmGetDisplayBufferNum")?,
        resolve!(fbm, c"FbmEmptyPictureNum")?,
    ])
}

#[cfg(feature = "driver")]
pub(crate) fn hevc_fbm_counts(api: *const cc_stream_codec_api) -> Option<[FbmCount; 3]> {
    fbm_counts(CC_CODEC_H265, api)
}

#[no_mangle]
pub extern "C" fn cc_stream_vp9_p2_runtime_ready() -> c_int {
    // A loaded VP9 anchor with the required FBM interface is a candidate;
    // Init and actual per-frame split-10 checks decide if it can deliver P2.
    load_codec(CC_CODEC_VP9).is_ok() as c_int
}

// Inspect SONAME, not basename: an object loaded under a different filename
// could still duplicate a required SONAME in this namespace.
fn verify_runtime<const N: usize>(root: &Handle, libs: &[&CStr; N]) -> Option<()> {
    let ns = root.namespace()?;
    let mut map = root.map()?.as_ptr();
    unsafe {
        while !(*map).l_prev.is_null() {
            map = (*map).l_prev;
        }
    }
    let mut seen = [false; N];
    while !map.is_null() {
        let path = canonical(unsafe { map_path(map) }?).ok()?;
        let index = checks::with_soname(path.as_cstr(), |soname| {
            libs.iter().position(|name| Some(*name) == soname)
        })?;
        if let Some(i) = index {
            // The lookup must resolve to this exact map in the root namespace.
            let loaded = Handle::open(ns, libs[i], NOLOAD)?;
            if seen[i] || loaded.namespace()? != ns || loaded.map()?.as_ptr() != map {
                return None;
            }
            seen[i] = true;
        }
        map = unsafe { (*map).l_next };
    }
    seen.into_iter().all(|found| found).then_some(())
}

// Only the already verified/published XVID root may qualify. Failure is
// cached independently and never disables Simple or mutates the loader API.
pub(crate) fn mpeg4_asp_runtime_ready() -> bool {
    let Ok(mut guard) = Guard::lock() else {
        return false;
    };
    let state = guard.state();
    if let Some(matched) = state.mpeg4_asp {
        return matched;
    }
    let Some(root) = state.roots[CC_CODEC_MPEG4 as usize].as_ref() else {
        return false;
    };
    let matched = verify_runtime(root, &MPEG4_ASP_LIBS).is_some();
    state.mpeg4_asp = Some(matched);
    matched
}

// The loader checks the IOVA dependency arrangement. The live decoder still
// requires the VE callbacks, single linear output, and actual return evidence.
pub(crate) fn jpeg_iova_runtime_ready() -> bool {
    let Ok(mut guard) = Guard::lock() else {
        return false;
    };
    let state = guard.state();
    if let Some(matched) = state.jpeg_iova {
        return matched;
    }
    let Some(root) = state.roots[CC_CODEC_JPEG as usize].as_ref() else {
        return false;
    };
    let matched = verify_runtime(root, &JPEG_IOVA_LIBS).is_some();
    state.jpeg_iova = Some(matched);
    matched
}

// The external callbacks can reenter. Read/write fields using raw pointers
// and never hold a reference to the probe across a callback.
unsafe extern "C" fn probe_request(
    opaque: *mut c_void,
    fbm: *mut c_void,
    p: *mut VideoPicture,
) -> c_int {
    let probe = opaque.cast::<cc_stream_fbm_probe>();
    unsafe {
        if (*probe).requested != 0 {
            (*probe).ambiguous = 1;
            return -(ENOTSUP as c_int);
        }
        (*probe).requested = 1;
        if fbm.is_null() || p.is_null() {
            return -(EINVAL as c_int);
        }
        let Some(request) = (*probe).callbacks.request else {
            return -(EINVAL as c_int);
        };
        if request((*probe).callbacks.opaque, fbm, p) != 0 {
            return -(EINVAL as c_int);
        }
        (*probe).fbm = fbm;
        (*probe).picture = p;
    }
    0
}

unsafe extern "C" fn probe_return(opaque: *mut c_void, fbm: *mut c_void, p: *mut VideoPicture) {
    let probe = opaque.cast::<cc_stream_fbm_probe>();
    unsafe {
        if (*probe).fbm == fbm && (*probe).picture == p {
            (*probe).released = 1;
        }
        if let Some(returned) = (*probe).callbacks.returned {
            returned((*probe).callbacks.opaque, fbm, p);
        }
    }
}

unsafe extern "C" fn probe_destroy(opaque: *mut c_void, fbm: *mut c_void) {
    let probe = opaque.cast::<cc_stream_fbm_probe>();
    unsafe {
        if (*probe).fbm == fbm {
            (*probe).released = 1;
        }
        if let Some(destroy) = (*probe).callbacks.destroy {
            destroy((*probe).callbacks.opaque, fbm);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn cc_stream_fbm_probe_init(
    probe: *mut cc_stream_fbm_probe,
    callbacks: *const cc_fbm_scope,
) {
    let callbacks = unsafe { callbacks.read() };
    unsafe {
        probe.write(cc_stream_fbm_probe {
            scope: cc_fbm_scope {
                opaque: probe.cast(),
                request: Some(probe_request),
                returned: Some(probe_return),
                destroy: Some(probe_destroy),
                vp8_result: None,
            },
            callbacks,
            fbm: null_mut(),
            picture: null_mut(),
            requested: 0,
            ambiguous: 0,
            released: 0,
        });
    }
}

#[no_mangle]
pub unsafe extern "C" fn cc_stream_fbm_probe_complete(
    probe: *const cc_stream_fbm_probe,
    decode_result: c_int,
    expected: *const VideoPicture,
) -> c_int {
    unsafe {
        if (*probe).ambiguous != 0 || (*probe).picture.is_null() {
            return -(ENOTSUP as c_int);
        }
        if (decode_result != VDECODE_RESULT_FRAME_DECODED as c_int
            && decode_result != VDECODE_RESULT_KEYFRAME_DECODED as c_int)
            || (*probe).released != 0
            || expected != (*probe).picture.cast_const()
        {
            return -(EIO as c_int);
        }
    }
    0
}
