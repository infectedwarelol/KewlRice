use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};

type Payload = Box<dyn Any + Send>;
type Job = Box<dyn FnOnce() -> Payload + Send>;
type Completion = Box<dyn FnOnce(Payload)>;

thread_local! {
    static PENDING: RefCell<HashMap<u64, Completion>> = RefCell::new(HashMap::new());
    static NEXT_ID: Cell<u64> = const { Cell::new(0) };
}

fn register<T: 'static>(on_done: impl FnOnce(T) + 'static) -> u64 {
    let id = NEXT_ID.with(|next| {
        let id = next.get();
        next.set(id + 1);
        id
    });
    let completion: Completion = Box::new(move |payload: Payload| {
        if let Ok(result) = payload.downcast::<T>() {
            on_done(*result);
        }
    });
    PENDING.with(|pending| pending.borrow_mut().insert(id, completion));
    id
}

fn deliver(id: u64, payload: Payload) {
    glib::MainContext::default().invoke(move || {
        let completion = PENDING.with(|pending| pending.borrow_mut().remove(&id));
        if let Some(completion) = completion {
            completion(payload);
        }
    });
}

pub struct Worker {
    sender: RefCell<Option<Sender<(u64, Job)>>>,
    thread: RefCell<Option<JoinHandle<()>>>,
}

impl Worker {
    pub fn start() -> Self {
        let (sender, receiver) = mpsc::channel::<(u64, Job)>();
        let thread = thread::spawn(move || {
            for (id, job) in receiver {
                deliver(id, job());
            }
        });
        Worker {
            sender: RefCell::new(Some(sender)),
            thread: RefCell::new(Some(thread)),
        }
    }

    pub fn submit<T: Send + 'static>(
        &self,
        task: impl FnOnce() -> T + Send + 'static,
        on_done: impl FnOnce(T) + 'static,
    ) {
        let id = register(on_done);
        let job: Job = Box::new(move || Box::new(task()) as Payload);
        let sent = self
            .sender
            .borrow()
            .as_ref()
            .is_some_and(|sender| sender.send((id, job)).is_ok());
        if !sent {
            PENDING.with(|pending| pending.borrow_mut().remove(&id));
        }
    }

    pub fn shutdown(&self) {
        self.sender.borrow_mut().take();
        if let Some(thread) = self.thread.borrow_mut().take() {
            let _ = thread.join();
        }
    }
}

pub fn spawn<T: Send + 'static>(task: impl FnOnce() -> T + Send + 'static, on_done: impl FnOnce(T) + 'static) {
    let id = register(on_done);
    thread::spawn(move || deliver(id, Box::new(task())));
}
