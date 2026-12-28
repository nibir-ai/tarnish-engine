//! One active renderer, with I/O and frame production off the window thread.
use crate::{
    ipc::{Draw, Frame, Session},
    loader::Loader,
};
use anyhow::Result;
use rune::Waker;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender, SyncSender},
    },
    time::{Duration, Instant},
};
use tarnish_engine::View;
use url::Url;

pub struct Request {
    pub view: View,
    pub click: Option<usize>,
    pub start: Instant,
    pub kind: &'static str,
}
pub struct Reply {
    pub url: Url,
    pub frame: Frame,
    pub timing: Option<(Instant, &'static str)>,
}
pub struct Worker {
    cancel: Arc<AtomicBool>,
    pub send: Sender<Request>,
    pub receive: Receiver<Result<Reply>>,
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl Worker {
    pub fn new(loader: &Loader, url: Url, wake: Waker) -> Self {
        let loader = loader.navigation();
        let cancel = loader.cancelled.clone();
        let (send, input) = mpsc::channel();
        let (output, receive) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            if let Err(error) = run(loader, url, input, &output, &wake) {
                let _ = output.send(Err(error));
                wake();
            }
        });
        Self {
            cancel,
            send,
            receive,
        }
    }
}

fn run(
    loader: Loader,
    url: Url,
    input: Receiver<Request>,
    output: &SyncSender<Result<Reply>>,
    wake: &Waker,
) -> Result<()> {
    let Ok(first) = input.recv() else {
        return Ok(());
    };
    let cancel = loader.cancelled.clone();
    let mut session = Session::begin(loader, url, false)?;
    let mut view = first.view;
    let mut next = Some(first);
    while !cancel.load(Ordering::Relaxed) {
        let mut click = None;
        let mut timing = None;
        if let Some(r) = next.take() {
            view = r.view;
            click = r.click;
            timing = Some((r.start, r.kind));
        }
        let frame = session.draw(Draw { view, click })?;
        if output
            .send(Ok(Reply {
                url: session.url.clone(),
                frame,
                timing,
            }))
            .is_err()
        {
            break;
        }
        wake();
        // Never wait on network I/O in a Rune callback. Yield to input between batches.
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Ok(());
            }
            if session.loading() {
                let changed = session.pump(Duration::from_millis(25))?;
                match input.try_recv() {
                    Ok(r) => next = Some(r),
                    Err(mpsc::TryRecvError::Disconnected) => return Ok(()),
                    Err(_) if !changed => continue,
                    Err(_) => {}
                }
            } else if let Some(wait) = session.next_wake() {
                match input.recv_timeout(wait.max(Duration::from_millis(16))) {
                    Ok(r) => next = Some(r),
                    Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
            } else {
                let Ok(r) = input.recv() else { return Ok(()) };
                next = Some(r);
            }
            break;
        }
    }
    Ok(())
}
