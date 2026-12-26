use std::io;
use std::os::fd::{AsFd, OwnedFd};
use std::ptr::NonNull;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use iced::futures::SinkExt;
use iced::futures::channel::mpsc::Sender;
use iced::window::raw_window_handle::RawDisplayHandle;
use iced::{Task, stream, task, window};
use tokio::io::AsyncReadExt;
use tokio::io::unix::AsyncFd;
use tokio::net::unix::pipe::Receiver as PipeReader;
use tokio::sync::mpsc;
use wayland_backend::client::Backend;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_data_device::{self, WlDataDevice};
use wayland_client::protocol::wl_data_device_manager::{DndAction, WlDataDeviceManager};
use wayland_client::protocol::wl_data_offer::{self, WlDataOffer};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_seat::{self, WlSeat};
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle, event_created_child};

use super::{Arrival, links};

const FILES: &str = "text/uri-list";
const PICTURES: [&str; 3] = ["image/png", "image/jpeg", "image/webp"];
const TEXT: [&str; 2] = ["text/plain;charset=utf-8", "text/plain"];

// the other program can be slow, stuck or endless
const READ_LIMIT: Duration = Duration::from_secs(20);
const LARGEST: u64 = 64 * 1024 * 1024;
const WAITING: usize = 16;

pub struct Clipboard {
    requests: mpsc::Sender<()>,
    // the window has to outlive what looks at its connection
    _watcher: task::Handle,
}

impl Clipboard {
    // nothing for text, the field takes that itself
    pub fn paste(&self) -> Task<Arrival> {
        let _ = self.requests.try_send(());

        Task::none()
    }
}

/*
 * winit neither tells about drops on wayland nor reads pictures from the clipboard. both are
 * only offered to the program whose window is in front, so this joins the connection of the
 * window instead of opening one of its own
 */
pub fn watch(window: window::Id) -> (Clipboard, Task<Arrival>) {
    let (requests, inbox) = mpsc::channel(WAITING);
    // a task can only be started once, the lock hands it over
    let inbox = Mutex::new(Some(inbox));

    let connect = window::run(window, |window| {
        let handle = window.display_handle().ok()?;

        let RawDisplayHandle::Wayland(display) = handle.as_raw() else {
            return None;
        };

        Some(join(display.display))
    });

    let watch = connect.then(move |connection| {
        let inbox = inbox.lock().unwrap_or_else(PoisonError::into_inner).take();

        let (Some(connection), Some(inbox)) = (connection, inbox) else {
            return Task::none();
        };

        Task::stream(stream::channel(WAITING, async move |arrivals| {
            if let Err(error) = listen(connection, inbox, arrivals).await {
                log::warn!("nothing can be dropped or pasted but text: {error}");
            }
        }))
    });
    let (watch, handle) = watch.abortable();

    let clipboard = Clipboard {
        requests,
        _watcher: handle.abort_on_drop(),
    };

    (clipboard, watch)
}

fn join(display: NonNull<std::ffi::c_void>) -> Connection {
    // safety: the display belongs to the window, and the app drops its Clipboard, which stops
    // the watcher, before the window closes
    let backend = unsafe { Backend::from_foreign_display(display.as_ptr().cast()) };

    Connection::from_backend(backend)
}

type Problem = Box<dyn std::error::Error + Send + Sync>;

// what other programs offer right now
#[derive(Default)]
struct Offers {
    copied: Option<WlDataOffer>,
    dragged: Option<WlDataOffer>,
    // set for one round, right after something was dropped
    dropped: Option<WlDataOffer>,
    has_hover_changed: bool,
}

// the kinds of data one offer has
type Kinds = Mutex<Vec<String>>;

async fn listen(
    connection: Connection,
    mut requests: mpsc::Receiver<()>,
    mut arrivals: Sender<Arrival>,
) -> Result<(), Problem> {
    // its answer comes through the same socket that the window reads
    let setup = {
        let connection = connection.clone();

        tokio::task::spawn_blocking(move || registry_queue_init::<Offers>(&connection)).await?
    };
    let (globals, mut queue) = setup?;
    let handle = queue.handle();
    let manager: WlDataDeviceManager = globals.bind(&handle, 3..=3, ())?;
    let seat: WlSeat = globals.bind(&handle, 1..=1, ())?;
    let _device = manager.get_data_device(&seat, &handle, ());

    connection.flush()?;

    let own_end = connection.as_fd().try_clone_to_owned()?;
    // safety: the socket owns this copy, so it stays open for as long as it is watched
    let socket = unsafe { AsyncFd::register(own_end) }?;
    let mut offers = Offers::default();

    loop {
        queue.dispatch_pending(&mut offers)?;
        connection.flush()?;

        if std::mem::take(&mut offers.has_hover_changed) {
            let is_hovered = offers.dragged.is_some();
            let _ = arrivals.send(Arrival::Hovered(is_hovered)).await;
        }

        if let Some(offer) = offers.dropped.take() {
            let files = read_files(&connection, &offer).await;

            offer.finish();
            offer.destroy();
            connection.flush()?;
            tell(&mut arrivals, files).await;
        }

        tokio::select! {
            ready = socket.readable() => {
                ready?.clear_ready();
                read_events(&queue)?;
            }
            request = requests.recv() => {
                if request.is_none() {
                    return Ok(());
                }

                if let Some(offer) = &offers.copied {
                    let pasted = read_copied(&connection, offer).await;

                    tell(&mut arrivals, pasted).await;
                }
            }
        }
    }
}

// the window can have read everything already, then the events wait in the queue
fn read_events(queue: &EventQueue<Offers>) -> Result<(), Problem> {
    let Some(guard) = queue.prepare_read() else {
        return Ok(());
    };

    match guard.read() {
        Ok(_) => Ok(()),
        Err(wayland_client::backend::WaylandError::Io(error))
            if error.kind() == io::ErrorKind::WouldBlock =>
        {
            Ok(())
        }
        Err(error) => Err(error.into()),
    }
}

async fn tell(arrivals: &mut Sender<Arrival>, arrival: Result<Option<Arrival>, Problem>) {
    match arrival {
        Ok(Some(arrival)) => {
            let _ = arrivals.send(arrival).await;
        }
        Ok(None) => {}
        Err(error) => log::warn!("failed to read what another program offers: {error}"),
    }
}

fn has_kind(offer: &WlDataOffer, wanted: &str) -> bool {
    offer.data::<Kinds>().is_some_and(|kinds| {
        let kinds = kinds.lock().unwrap_or_else(PoisonError::into_inner);

        kinds.iter().any(|kind| kind == wanted)
    })
}

async fn read_files(connection: &Connection, offer: &WlDataOffer) -> Result<Option<Arrival>, Problem> {
    let list = read(connection, offer, FILES).await?;
    let files = links::read_files(&String::from_utf8_lossy(&list));

    Ok((!files.is_empty()).then_some(Arrival::Files(files)))
}

// files, or a picture without any text
async fn read_copied(connection: &Connection, offer: &WlDataOffer) -> Result<Option<Arrival>, Problem> {
    if has_kind(offer, FILES) {
        return read_files(connection, offer).await;
    }

    if TEXT.iter().any(|kind| has_kind(offer, kind)) {
        return Ok(None);
    }

    let Some(kind) = PICTURES.iter().find(|kind| has_kind(offer, kind)) else {
        return Ok(None);
    };

    let picture = read(connection, offer, kind).await?;

    Ok((!picture.is_empty()).then_some(Arrival::Picture(picture)))
}

async fn read(connection: &Connection, offer: &WlDataOffer, kind: &str) -> Result<Vec<u8>, Problem> {
    let (reader, writer) = io::pipe()?;

    offer.receive(String::from(kind), writer.as_fd());
    // the other program has to get its end before it can write, and ours has to close
    connection.flush()?;
    drop(writer);

    let mut bytes = Vec::new();
    let mut reader = PipeReader::from_owned_fd(OwnedFd::from(reader))?.take(LARGEST + 1);

    tokio::time::timeout(READ_LIMIT, reader.read_to_end(&mut bytes)).await??;

    if bytes.len() as u64 > LARGEST {
        return Err("it is too large".into());
    }

    Ok(bytes)
}

impl Dispatch<WlDataDevice, ()> for Offers {
    fn event(
        offers: &mut Self,
        _: &WlDataDevice,
        event: wl_data_device::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_device::Event::Enter { serial, id, .. } => {
                let Some(offer) = id else {
                    return;
                };

                // turned down, so the pointer shows that it cannot be dropped here
                if !has_kind(&offer, FILES) {
                    offer.accept(serial, None);
                    offers.dragged = None;

                    return;
                }

                offer.accept(serial, Some(String::from(FILES)));
                offer.set_actions(DndAction::Copy, DndAction::Copy);
                offers.dragged = Some(offer);
                offers.has_hover_changed = true;
            }
            wl_data_device::Event::Leave => {
                if let Some(offer) = offers.dragged.take() {
                    offer.destroy();
                    offers.has_hover_changed = true;
                }
            }
            wl_data_device::Event::Drop => {
                offers.dropped = offers.dragged.take();
                offers.has_hover_changed = true;
            }
            wl_data_device::Event::Selection { id } => {
                if let Some(old) = std::mem::replace(&mut offers.copied, id) {
                    old.destroy();
                }
            }
            _ => {}
        }
    }

    event_created_child!(Offers, WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (WlDataOffer, Kinds::default()),
    ]);
}

impl Dispatch<WlDataOffer, Kinds> for Offers {
    fn event(
        _: &mut Self,
        _: &WlDataOffer,
        event: wl_data_offer::Event,
        kinds: &Kinds,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_data_offer::Event::Offer { mime_type } = event {
            kinds
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(mime_type);
        }
    }
}

// these have nothing to say that matters here
impl Dispatch<WlRegistry, GlobalListContents> for Offers {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlSeat, ()> for Offers {
    fn event(
        _: &mut Self,
        _: &WlSeat,
        _: wl_seat::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

wayland_client::delegate_noop!(Offers: WlDataDeviceManager);
