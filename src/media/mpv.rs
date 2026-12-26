// the few functions of libmpv that a video needs. the library is only opened with the first
// video: the app starts without it, and until then it takes no memory
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::Path;
use std::ptr;
use std::sync::{Arc, LazyLock};
use std::thread;
use std::time::{Duration, Instant};

use libloading::Library;

#[cfg(windows)]
const LIBRARY: &str = "libmpv-2.dll";
#[cfg(not(windows))]
const LIBRARY: &str = "libmpv.so.2";

type Options = [(&'static str, &'static str)];

// a file is only read as a video, and leads to no other file. it can come from a stranger
const READING: &Options = &[
    ("config", "no"),
    ("ytdl", "no"),
    ("load-scripts", "no"),
    ("autoload-files", "no"),
    ("access-references", "no"),
    ("demuxer", "lavf"),
    ("demuxer-lavf-format", "mov"),
    // the file is on this computer, there is no need to hold much of it
    ("cache", "no"),
    ("demuxer-max-bytes", "8MiB"),
    ("demuxer-max-back-bytes", "1MiB"),
];

const PLAYING: &Options = &[
    ("vo", "libmpv"),
    ("ao", if cfg!(test) { "null" } else { "" }),
    ("audio-client-name", "whatsup-rs"),
    // without a sound card the pictures still move
    ("audio-fallback-to-null", "yes"),
    // the last picture stays
    ("keep-open", "yes"),
    // the usual way to scale keeps two cores busy, this one a tenth of that
    ("sws-allow-zimg", "no"),
    ("sws-fast", "yes"),
    ("vd-lavc-threads", "2"),
];

// what every phone plays. some refuse a video that names a higher level or has all 256 shades,
// as screen recorders like to write them
const CONVERTING: &Options = &[
    ("of", "mp4"),
    ("ofopts", "movflags=+faststart"),
    ("ovc", ENCODER.0),
    ("ovcopts", ENCODER.1),
    ("oac", "aac"),
    ("oacopts", "b=128k"),
    ("audio-channels", "stereo"),
    (
        "vf",
        "lavfi=[scale=w=min(iw\\,1920):h=min(ih\\,1920):force_original_aspect_ratio=decrease\
         :force_divisible_by=2:out_range=tv,format=yuv420p,setsar=1]",
    ),
];
// the mpv that comes with the windows version has no x264, windows itself can do it
const ENCODER: (&str, &str) = if cfg!(windows) {
    ("h264_mf", "rate_control=quality,quality=70,profile=100")
} else {
    ("libx264", "preset=veryfast,crf=23,profile=high,level=4.2,maxrate=8M,bufsize=16M")
};
const LONGEST_CONVERSION: Duration = Duration::from_secs(10 * 60);

const END_OF_FILE: c_int = 7;
const HAS_PICTURE: u64 = 1;

const API: c_int = 1;
const SIZE: c_int = 17;
const FORMAT: c_int = 18;
const STRIDE: c_int = 19;
const PIXELS: c_int = 20;

#[repr(C)]
struct Parameter {
    kind: c_int,
    data: *mut c_void,
}

impl Parameter {
    const END: Self = Self {
        kind: 0,
        data: ptr::null_mut(),
    };

    fn new<T>(kind: c_int, data: *const T) -> Self {
        Self {
            kind,
            data: data.cast_mut().cast(),
        }
    }
}

type Core = *mut c_void;
type Text = *const c_char;

// names each function once, and reads its type from the field
macro_rules! functions {
    ($($name:ident: $kind:ty,)*) => {
        struct Functions {
            $($name: $kind,)*
            // the functions are gone when it is closed
            _library: Library,
        }

        impl Functions {
            fn load() -> Result<Self, libloading::Error> {
                // SAFETY: the types are those of client.h and render.h, which are stable
                // within the version that is part of the name of the library
                unsafe {
                    let library = Library::new(LIBRARY)?;

                    Ok(Self {
                        $($name: *library.get(stringify!($name).as_bytes())?,)*
                        _library: library,
                    })
                }
            }
        }
    };
}

functions! {
    mpv_create: unsafe extern "C" fn() -> Core,
    mpv_initialize: unsafe extern "C" fn(Core) -> c_int,
    mpv_terminate_destroy: unsafe extern "C" fn(Core),
    mpv_set_option_string: unsafe extern "C" fn(Core, Text, Text) -> c_int,
    mpv_set_property_string: unsafe extern "C" fn(Core, Text, Text) -> c_int,
    mpv_get_property_string: unsafe extern "C" fn(Core, Text) -> *mut c_char,
    mpv_free: unsafe extern "C" fn(*mut c_void),
    mpv_command: unsafe extern "C" fn(Core, *const Text) -> c_int,
    mpv_wait_event: unsafe extern "C" fn(Core, f64) -> *const c_int,
    mpv_render_context_create: unsafe extern "C" fn(*mut Core, Core, *const Parameter) -> c_int,
    mpv_render_context_update: unsafe extern "C" fn(Core) -> u64,
    mpv_render_context_render: unsafe extern "C" fn(Core, *const Parameter) -> c_int,
    mpv_render_context_free: unsafe extern "C" fn(Core),
}

static MPV: LazyLock<Result<Functions, String>> =
    LazyLock::new(|| Functions::load().map_err(|error| error.to_string()));

fn mpv() -> Result<&'static Functions, String> {
    MPV.as_ref().map_err(Clone::clone)
}

// one open video with its sound
pub struct Player {
    core: Core,
    mpv: &'static Functions,
}

// SAFETY: mpv allows calls for a core from any thread. only `has_ended` must not run twice at
// the same time, and just the thread that opens the video calls it
unsafe impl Send for Player {}
unsafe impl Sync for Player {}

impl Player {
    pub fn open(path: &Path) -> Result<Self, String> {
        Self::start(path, READING.iter().chain(PLAYING).copied())
    }

    fn start<'a>(
        path: &Path,
        options: impl Iterator<Item = (&'a str, &'a str)>,
    ) -> Result<Self, String> {
        let mpv = mpv()?;
        // SAFETY: the core is checked below
        let core = unsafe { (mpv.mpv_create)() };

        if core.is_null() {
            return Err(String::from("mpv does not start"));
        }

        let player = Self { core, mpv };

        for (name, value) in options {
            let (name, value) = (to_text(name), to_text(value));

            // an option that this version does not have is no reason to stop
            // SAFETY: both texts live longer than the call
            unsafe { (mpv.mpv_set_option_string)(core, name.as_ptr(), value.as_ptr()) };
        }

        // SAFETY: the core is alive as long as the player
        if unsafe { (mpv.mpv_initialize)(core) } < 0 {
            return Err(String::from("mpv does not start"));
        }

        player.command(&["loadfile", &path.to_string_lossy()]);

        Ok(player)
    }

    pub fn command(&self, words: &[&str]) {
        let words: Vec<CString> = words.iter().map(|word| to_text(word)).collect();
        let mut list: Vec<Text> = words.iter().map(|word| word.as_ptr()).collect();
        list.push(ptr::null());

        // SAFETY: the list ends with a null, and its words live longer than the call
        unsafe { (self.mpv.mpv_command)(self.core, list.as_ptr()) };
    }

    pub fn set(&self, name: &str, value: &str) {
        let (name, value) = (to_text(name), to_text(value));

        // SAFETY: both texts live longer than the call
        unsafe { (self.mpv.mpv_set_property_string)(self.core, name.as_ptr(), value.as_ptr()) };
    }

    // none while mpv does not know it
    pub fn get(&self, name: &str) -> Option<String> {
        let name = to_text(name);

        // SAFETY: mpv gives a text that is ours until it is freed
        unsafe {
            let value = (self.mpv.mpv_get_property_string)(self.core, name.as_ptr());

            if value.is_null() {
                return None;
            }

            let text = CStr::from_ptr(value).to_string_lossy().into_owned();
            (self.mpv.mpv_free)(value.cast());

            Some(text)
        }
    }

    pub fn number(&self, name: &str) -> Option<f64> {
        self.get(name)?.parse().ok()
    }

    // it could not be opened, or there is nothing in it to play
    pub fn has_ended(&self) -> bool {
        loop {
            // SAFETY: an event begins with its number, and lives until the next call
            match unsafe { *(self.mpv.mpv_wait_event)(self.core, 0.0) } {
                0 => return false,
                END_OF_FILE => return true,
                _ => {}
            }
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        // SAFETY: nobody else has the core any more, a screen keeps its player alive
        unsafe { (self.mpv.mpv_terminate_destroy)(self.core) };
    }
}

// where the pictures of a player go
pub struct Screen {
    context: Core,
    player: Arc<Player>,
}

// SAFETY: the context belongs to no thread, and `&mut` keeps calls apart
unsafe impl Send for Screen {}

impl Screen {
    pub fn new(player: Arc<Player>) -> Result<Self, String> {
        let mut context = ptr::null_mut();
        let parameters = [Parameter::new(API, c"sw".as_ptr()), Parameter::END];

        // SAFETY: the parameters live longer than the call
        let result = unsafe {
            (player.mpv.mpv_render_context_create)(&mut context, player.core, parameters.as_ptr())
        };

        if result < 0 {
            return Err(String::from("mpv cannot draw"));
        }

        Ok(Self { context, player })
    }

    pub fn has_new_picture(&mut self) -> bool {
        // SAFETY: the context is alive as long as the screen
        unsafe { (self.player.mpv.mpv_render_context_update)(self.context) & HAS_PICTURE != 0 }
    }

    // waits for the moment the picture belongs to. red, green, blue and alpha for each pixel
    pub fn paint(&mut self, width: u32, height: u32) -> Vec<u8> {
        let size = [width as c_int, height as c_int];
        let stride = width as usize * 4;
        let mut pixels = vec![0_u8; stride * height as usize];

        let parameters = [
            Parameter::new(SIZE, size.as_ptr()),
            Parameter::new(FORMAT, c"rgb0".as_ptr()),
            Parameter::new(STRIDE, &stride),
            Parameter::new(PIXELS, pixels.as_mut_ptr()),
            Parameter::END,
        ];

        // SAFETY: there is room for every row of this size
        unsafe { (self.player.mpv.mpv_render_context_render)(self.context, parameters.as_ptr()) };

        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel[3] = 255;
        }

        pixels
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        // SAFETY: the player is still here, mpv wants the context to end first
        unsafe { (self.player.mpv.mpv_render_context_free)(self.context) };
    }
}

// writes the video again in the way that phones expect it. takes some seconds, so not on the
// thread that draws
pub fn convert(from: &Path, to: &Path) -> Result<(), String> {
    let target = to.to_string_lossy();
    let options = READING.iter().chain(CONVERTING).copied();
    let player = Player::start(from, options.chain([("o", &*target)]))?;
    let latest = Instant::now() + LONGEST_CONVERSION;

    while !player.has_ended() {
        if Instant::now() > latest {
            return Err(String::from("the video takes too long to convert"));
        }

        thread::sleep(Duration::from_millis(30));
    }

    // the end of the file is written now
    drop(player);

    match to.metadata() {
        Ok(about) if about.len() > 0 => Ok(()),
        _ => Err(String::from("the video could not be converted")),
    }
}

// a zero would end the text early
fn to_text(text: &str) -> CString {
    CString::new(text.replace('\0', "")).unwrap_or_default()
}
