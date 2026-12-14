//! Jobs that need the installed Office programs: Excel to recalculate a
//! workbook, PowerPoint to draw slides. Both are driven through COM. Files are
//! opened with macros off and links left alone.

use std::{
    mem::ManuallyDrop,
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc,
    time::Duration,
};

use windows::{
    Win32::{
        Foundation::HWND,
        System::{
            Com::{
                CLSCTX_LOCAL_SERVER, CLSIDFromProgID, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
                CoUninitialize, DISPATCH_FLAGS, DISPATCH_METHOD, DISPATCH_PROPERTYGET, DISPATCH_PROPERTYPUT,
                DISPPARAMS, EXCEPINFO, IDispatch,
            },
            Ole::DISPID_PROPERTYPUT,
            Variant::VARIANT,
        },
        UI::WindowsAndMessaging::GetWindowThreadProcessId,
    },
    core::{BSTR, GUID, PCWSTR},
};

/// How long Excel may work before it is taken to be stuck.
const PATIENCE: Duration = Duration::from_secs(180);
/// `msoAutomationSecurityForceDisable`: open files with every macro off.
const NO_MACROS: i32 = 3;

/// COM for the current thread, released when dropped.
struct Com;

impl Com {
    fn start() -> Result<Self, String> {
        // SAFETY: paired with CoUninitialize in drop, on the same thread.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok().map_err(|e| e.to_string())?;
        Ok(Self)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: every object was dropped before this guard.
        unsafe { CoUninitialize() }
    }
}

struct Object(IDispatch);

impl Object {
    fn create(program: &str) -> Result<Self, String> {
        let name: Vec<u16> = format!("{program}.Application").encode_utf16().chain([0]).collect();
        // SAFETY: the name is a terminated string that outlives the call.
        unsafe {
            let class = CLSIDFromProgID(PCWSTR(name.as_ptr())).map_err(|_| format!("{program} is not installed"))?;
            CoCreateInstance(&class, None, CLSCTX_LOCAL_SERVER)
                .map(Self)
                .map_err(|e| format!("{program} did not start: {e}"))
        }
    }

    fn invoke(&self, name: &str, kind: DISPATCH_FLAGS, mut args: Vec<VARIANT>) -> Result<VARIANT, String> {
        let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let names = [PCWSTR(wide.as_ptr())];
        let mut id = 0;
        // Arguments are passed last first.
        args.reverse();
        let mut put = DISPID_PROPERTYPUT;
        let putting = kind == DISPATCH_PROPERTYPUT;
        let params = DISPPARAMS {
            rgvarg: args.as_mut_ptr(),
            rgdispidNamedArgs: if putting { &mut put } else { std::ptr::null_mut() },
            cArgs: args.len() as u32,
            cNamedArgs: u32::from(putting),
        };
        let mut result = VARIANT::default();
        let mut info = EXCEPINFO::default();
        // SAFETY: every pointer refers to a local that outlives the calls.
        let called = unsafe {
            self.0
                .GetIDsOfNames(&GUID::zeroed(), names.as_ptr(), 1, 0x400, &mut id)
                .map_err(|e| format!("{name}: {e}"))?;
            self.0.Invoke(id, &GUID::zeroed(), 0x400, kind, &params, Some(&mut result), Some(&mut info), None)
        };
        let [description, source, help] = [&mut info.bstrDescription, &mut info.bstrSource, &mut info.bstrHelpFile]
            // SAFETY: the callee hands over these strings; each is freed once, here.
            .map(|s| unsafe { ManuallyDrop::take(s) });
        drop((source, help));
        match called {
            Ok(()) => Ok(result),
            Err(e) if description.is_empty() => Err(format!("{name}: {e}")),
            Err(_) => Err(format!("{name}: {description}")),
        }
    }

    fn call(&self, name: &str, args: Vec<VARIANT>) -> Result<VARIANT, String> {
        self.invoke(name, DISPATCH_FLAGS(DISPATCH_METHOD.0 | DISPATCH_PROPERTYGET.0), args)
    }

    fn set(&self, name: &str, value: VARIANT) -> Result<(), String> {
        self.invoke(name, DISPATCH_PROPERTYPUT, vec![value]).map(drop)
    }

    fn object(&self, name: &str, args: Vec<VARIANT>) -> Result<Object, String> {
        let value = self.call(name, args)?;
        IDispatch::try_from(&value).map(Object).map_err(|e| format!("{name}: {e}"))
    }

    fn number(&self, name: &str) -> Result<i32, String> {
        let value = self.call(name, Vec::new())?;
        i32::try_from(&value).map_err(|e| format!("{name}: {e}"))
    }

    fn float(&self, name: &str) -> Result<f64, String> {
        let value = self.call(name, Vec::new())?;
        f64::try_from(&value).map_err(|e| format!("{name}: {e}"))
    }
}

fn text(value: &str) -> VARIANT {
    VARIANT::from(BSTR::from(value))
}

fn file(path: &Path) -> VARIANT {
    // Office wants backslashes.
    text(&path.to_string_lossy().replace('/', "\\"))
}

/// Kills the Excel this module started if it does not finish in time. A dialog
/// nobody can see would otherwise leave the chat waiting for ever.
fn watch(app: &Object) -> Option<mpsc::Sender<()>> {
    let window = app.number("Hwnd").ok()?;
    let mut process = 0;
    // SAFETY: the handle is only looked up, and the pointer is to a local.
    unsafe { GetWindowThreadProcessId(HWND(window as isize as *mut _), Some(&mut process)) };
    let (done, finished) = mpsc::channel();
    std::thread::spawn(move || {
        if process != 0 && finished.recv_timeout(PATIENCE) == Err(mpsc::RecvTimeoutError::Timeout) {
            let _ = Command::new("taskkill").args(["/F", "/PID", &process.to_string()]).output();
        }
    });
    Some(done)
}

/// Calculate every formula in a workbook and save it in place.
pub fn recalculate(path: &Path) -> Result<(), String> {
    let _com = Com::start()?;
    // Excel gives each caller its own instance, so quitting it is safe.
    let app = Object::create("Excel")?;
    let _watch = watch(&app);
    let result = (|| {
        app.set("DisplayAlerts", VARIANT::from(false))?;
        app.set("AutomationSecurity", VARIANT::from(NO_MACROS))?;
        app.set("AskToUpdateLinks", VARIANT::from(false))?;
        let books = app.object("Workbooks", Vec::new())?;
        // Path, do not update links, writable, format, and an empty password so
        // that a locked file fails instead of asking for one.
        let book = books.object("Open", vec![file(path), VARIANT::from(0), VARIANT::from(false), VARIANT::from(5), text("")])?;
        let saved = app.call("CalculateFullRebuild", Vec::new()).and_then(|_| book.call("Save", Vec::new()));
        let closed = book.call("Close", vec![VARIANT::from(false)]);
        saved.and(closed).map(drop)
    })();
    let _ = app.call("Quit", Vec::new());
    result
}

/// Draw the slides of a presentation as labelled grids. `names` are the slide
/// files in order. Returns the pictures written: `output`, or numbered copies of
/// it when the slides do not fit on one.
pub fn thumbnails(path: &Path, names: &[String], columns: usize, output: &Path) -> Result<Vec<PathBuf>, String> {
    const WIDTH: f64 = 300.0;
    const GAP: f64 = 20.0;
    const LABEL: f64 = 30.0;

    let columns = columns.clamp(1, 6);
    let _com = Com::start()?;
    // PowerPoint is shared with the user, so it is left as it was found. It is
    // not told to quit: that blocks for most of a minute, and once released it
    // closes by itself unless someone else is using it.
    let app = Object::create("PowerPoint")?;
    let presentations = app.object("Presentations", Vec::new())?;
    let security = app.number("AutomationSecurity").ok();
    let pictures = std::env::temp_dir().join(format!("ultron-slides-{}", uuid::Uuid::new_v4()));

    let result = (|| {
        std::fs::create_dir_all(&pictures).map_err(|e| e.to_string())?;
        app.set("AutomationSecurity", VARIANT::from(NO_MACROS))?;
        // Path, read only, untitled, without a window.
        let deck = presentations.object("Open", vec![file(path), VARIANT::from(-1), VARIANT::from(0), VARIANT::from(0)])?;
        let drawn = (|| {
            let setup = deck.object("PageSetup", Vec::new())?;
            let height = (WIDTH * setup.float("SlideHeight")? / setup.float("SlideWidth")?).round();
            let slides = deck.object("Slides", Vec::new())?;
            let mut drawn = Vec::new();
            for number in 1..=slides.number("Count")? {
                let slide = slides.object("Item", vec![VARIANT::from(number)])?;
                let hidden = slide.object("SlideShowTransition", Vec::new())?.number("Hidden")? != 0;
                let picture = pictures.join(format!("{number}.png"));
                slide.call("Export", vec![file(&picture), text("PNG"), VARIANT::from(WIDTH as i32 * 2), VARIANT::from(height as i32 * 2)])?;
                let name = names.get(number as usize - 1).cloned().unwrap_or_else(|| format!("slide {number}"));
                drawn.push((picture, if hidden { format!("{name} (hidden)") } else { name }));
            }
            Ok::<_, String>((height, drawn))
        })();
        let _ = deck.call("Close", Vec::new());
        let (height, drawn) = drawn?;
        if drawn.is_empty() {
            return Err("the presentation has no slides".into());
        }

        // PowerPoint also lays out the grid, on a blank page of its own.
        let pages = drawn.chunks(columns * (columns + 1));
        let many = pages.len() > 1;
        let mut written = Vec::new();
        for (page, slides) in pages.enumerate() {
            let rows = slides.len().div_ceil(columns);
            let wide = columns as f64 * (WIDTH + GAP) + GAP;
            let tall = rows as f64 * (height + LABEL + GAP) + GAP;
            let sheet = presentations.object("Add", vec![VARIANT::from(0)])?;
            let made = (|| {
                let setup = sheet.object("PageSetup", Vec::new())?;
                setup.set("SlideWidth", VARIANT::from(wide))?;
                setup.set("SlideHeight", VARIANT::from(tall))?;
                // Layout 12 is blank.
                let slide = sheet.object("Slides", Vec::new())?.object("Add", vec![VARIANT::from(1), VARIANT::from(12)])?;
                let shapes = slide.object("Shapes", Vec::new())?;
                for (i, (picture, label)) in slides.iter().enumerate() {
                    let x = GAP + (i % columns) as f64 * (WIDTH + GAP);
                    let y = GAP + (i / columns) as f64 * (height + LABEL + GAP);
                    // Orientation 1 is horizontal.
                    let caption = shapes.object("AddTextbox", [1.0, x, y, WIDTH, LABEL].map(VARIANT::from).into())?;
                    let words = caption.object("TextFrame", Vec::new())?.object("TextRange", Vec::new())?;
                    words.set("Text", text(label))?;
                    words.object("Font", Vec::new())?.set("Size", VARIANT::from(16.0))?;
                    words.object("ParagraphFormat", Vec::new())?.set("Alignment", VARIANT::from(2))?;
                    // Embedded, not linked.
                    let mut place = vec![file(picture), VARIANT::from(0), VARIANT::from(-1)];
                    place.extend([x, y + LABEL, WIDTH, height].map(VARIANT::from));
                    let line = shapes.object("AddPicture", place)?.object("Line", Vec::new())?;
                    line.set("Visible", VARIANT::from(-1))?;
                    line.object("ForeColor", Vec::new())?.set("RGB", VARIANT::from(0x0080_8080))?;
                }
                let target = if many {
                    let stem = output.file_stem().unwrap_or_default().to_string_lossy();
                    output.with_file_name(format!("{stem}-{}.jpg", page + 1))
                } else {
                    output.to_path_buf()
                };
                slide.call("Export", vec![file(&target), text("JPG"), VARIANT::from(wide as i32), VARIANT::from(tall as i32)])?;
                Ok::<_, String>(target)
            })();
            // Marked as saved so that closing does not ask.
            let _ = sheet.set("Saved", VARIANT::from(-1));
            let _ = sheet.call("Close", Vec::new());
            written.push(made?);
        }
        Ok(written)
    })();

    if let Some(level) = security {
        let _ = app.set("AutomationSecurity", VARIANT::from(level));
    }
    let _ = std::fs::remove_dir_all(&pictures);
    result
}
