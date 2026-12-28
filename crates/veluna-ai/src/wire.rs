//! The requests themselves: sending, reading as it arrives, and stopping.

use std::{
    future::Future,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use reqwest::{Client, RequestBuilder, Response, redirect::Policy};
use tokio::sync::Notify;

use crate::{Fault, sse::Events};

const CONNECT: Duration = Duration::from_secs(10);
/// The longest silence of an online service. Claude sends pings meanwhile.
const SILENCE: Duration = Duration::from_secs(90);
/// A model on this PC may first have to be read from an old disk.
const LOCAL_SILENCE: Duration = Duration::from_secs(300);
/// More than any list of models or refusal.
const LONGEST_BODY: usize = 4 * 1024 * 1024;

/// Ends an answer from another thread, at once.
#[derive(Clone, Default)]
pub struct Stop(Arc<(AtomicBool, Notify)>);

impl Stop {
    pub fn stop(&self) {
        self.0.0.store(true, Ordering::Release);
        self.0.1.notify_one();
    }

    #[must_use]
    pub fn stopped(&self) -> bool {
        self.0.0.load(Ordering::Acquire)
    }

    async fn wait(&self) {
        while !self.stopped() {
            self.0.1.notified().await;
        }
    }
}

pub(crate) struct Wire {
    client: Client,
    pub local: bool,
    /// Only to take it out of what a server says.
    key: String,
}

/// Why reading ended before the service was done.
pub(crate) enum End {
    Stopped,
    Failed(Fault),
}

impl From<Fault> for End {
    fn from(fault: Fault) -> Self {
        Self::Failed(fault)
    }
}

impl Wire {
    pub fn new(local: bool, key: &str) -> Result<Self, Fault> {
        let silence = if local { LOCAL_SILENCE } else { SILENCE };
        let mut client = Client::builder()
            .connect_timeout(CONNECT)
            .read_timeout(silence)
            // The key goes to the address the user chose and nowhere else.
            .redirect(Policy::none())
            .user_agent(concat!("Veluna/", env!("CARGO_PKG_VERSION")));
        if local {
            client = client.no_proxy();
        }
        Ok(Self {
            client: client.build().map_err(|error| fault(&error, local))?,
            local,
            key: key.to_owned(),
        })
    }

    pub fn get(&self, url: &str) -> RequestBuilder {
        self.client.get(url)
    }

    pub fn post(&self, url: &str) -> RequestBuilder {
        self.client.post(url)
    }

    /// Sends and reads a whole JSON answer.
    pub fn fetch(&self, request: RequestBuilder, stop: &Stop) -> Result<serde_json::Value, Fault> {
        let answer = run(stop, async {
            let mut response = self.send(request).await?;
            let body = self.body(&mut response).await?;
            serde_json::from_str(&body).map_err(|_| Fault::NotFound)
        });
        match answer {
            Ok(value) => Ok(value),
            Err(End::Stopped) => Err(Fault::Stopped),
            Err(End::Failed(fault)) => Err(fault),
        }
    }

    /// Sends and hands over each event as it arrives, until `event` says it
    /// was the last or the service closes.
    pub fn stream(
        &self,
        request: RequestBuilder,
        stop: &Stop,
        mut accepted: impl FnMut(),
        mut event: impl FnMut(&str) -> Result<bool, Fault>,
    ) -> Result<(), End> {
        run(stop, async {
            let mut response = self.send(request).await?;
            accepted();
            let mut events = Events::default();
            while let Some(piece) = response.chunk().await.map_err(|error| broken(&error))? {
                for data in events.push(&piece).map_err(|_| Fault::BrokeOff)? {
                    if event(&data)? {
                        return Ok(());
                    }
                }
            }
            Ok(())
        })
    }

    async fn send(&self, request: RequestBuilder) -> Result<Response, Fault> {
        let mut response = request
            .send()
            .await
            .map_err(|error| fault(&error, self.local))?;
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        if status.is_redirection() {
            return Err(Fault::NotFound);
        }
        let wait = response
            .headers()
            .get("retry-after")
            .and_then(|value| value.to_str().ok()?.parse().ok())
            .map(Duration::from_secs);
        let body = self.body(&mut response).await.unwrap_or_default();
        Err(Fault::from_status(status.as_u16(), wait, &body, &self.key))
    }

    async fn body(&self, response: &mut Response) -> Result<String, Fault> {
        let mut body = Vec::new();
        while let Some(piece) = response.chunk().await.map_err(|error| broken(&error))? {
            body.extend_from_slice(&piece);
            if body.len() > LONGEST_BODY {
                return Err(Fault::BrokeOff);
            }
        }
        Ok(String::from_utf8_lossy(&body).into_owned())
    }

    pub fn error(&self, error: &serde_json::Value) -> Fault {
        Fault::from_error(200, None, error, &self.key)
    }
}

fn fault(error: &reqwest::Error, local: bool) -> Fault {
    if error.is_builder() {
        Fault::BadAddress
    } else if error.is_connect() || !error.is_timeout() {
        // Before an answer begins, whatever fails is the way there.
        if local {
            Fault::LocalServerOff
        } else {
            Fault::Offline
        }
    } else {
        Fault::TimedOut
    }
}

fn broken(error: &reqwest::Error) -> Fault {
    if error.is_timeout() {
        Fault::TimedOut
    } else {
        Fault::BrokeOff
    }
}

/// Runs on this thread; a stop drops the work, which closes the connection.
fn run<T>(stop: &Stop, work: impl Future<Output = Result<T, Fault>>) -> Result<T, End> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| Fault::Refused(error.to_string()))?;
    runtime.block_on(async {
        let mut work = std::pin::pin!(work);
        let mut stopped = std::pin::pin!(stop.wait());
        std::future::poll_fn(|context| {
            // The stop first: nothing more is told once the user stopped it.
            if stopped.as_mut().poll(context).is_ready() {
                return std::task::Poll::Ready(Err(End::Stopped));
            }
            work.as_mut().poll(context).map_err(End::Failed)
        })
        .await
    })
}
