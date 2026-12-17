use super::*;
use crate::catalog::now;
use TileAction::*;
use http::{Error, HttpClient};
use std::sync::Mutex;

// Shared across view changes so resizing cannot bypass a server's Retry-After.
#[derive(Default)]
pub(super) struct Gate(Mutex<(Option<Instant>, u32)>);
impl Gate {
    pub fn remaining(&self) -> Option<Duration> {
        self.0
            .lock()
            .ok()?
            .0?
            .checked_duration_since(Instant::now())
    }
    pub fn fail(&self, e: Error) -> Duration {
        let mut guard = self.0.lock().unwrap();
        let delay = e.delay(guard.1);
        guard.0 = Some(Instant::now() + delay);
        guard.1 = guard.1.saturating_add(1);
        delay
    }
    pub fn reset(&self) {
        *self.0.lock().unwrap() = (None, 0)
    }
}
impl HttpClient for Worker {
    fn send(&self, r: http::Request<'_>) -> http::Result<http::Response> {
        if self.cancelled() {
            return Err(Error::Failed);
        }
        self.http.send(r)
    }
}
impl Worker {
    pub fn authorize(&self, store: &store::Store, g: &mut Value) -> http::Result<()> {
        let old = g.clone();
        oauth::authorize(self, g)?;
        if self.cancelled() {
            return Err(Error::Failed);
        }
        if old != *g
            && store
                .replace(self.key.parts().unwrap().1, &old, g)
                .is_none()
        {
            return Err(Error::Reauth);
        }
        Ok(())
    }
    pub fn revoke(&self, store: &store::Store, g: &mut Value) {
        let old = g.clone();
        oauth::clear(g);
        let id = self.key.parts().unwrap().1;
        if old != *g && store.replace(id, &old, g).is_none() && store.get(id).as_ref() == Some(&old)
        {
            let _ = store.replace(id, &old, g);
        }
    }
}
fn fetch(
    worker: &Worker,
    store: &store::Store,
    g: &mut Value,
) -> http::Result<(TileSnapshot, u64)> {
    let mut view = worker.snapshot(Status::Active);
    let mut actions = vec![RefreshTile];
    let at = now();
    let (ttl, interval) = if view.provider == "Weather" {
        let f = weather::forecast(worker, g, at)?;
        view.source_time = Some(f.model);
        actions.push(OpenForecast);
        let ttl = f.valid_until.saturating_sub(now()).min(7200);
        view.payload = LivePayload::Weather(f);
        (ttl, 1800.min(ttl))
    } else {
        worker.authorize(store, g)?;
        let token = g["access"].as_str().ok_or(Error::Reauth)?;
        actions.push(if g["web"] == true { OpenWeb } else { OpenApp });
        if view.provider == "Mail" {
            let n = graph::unread(worker, token)?;
            if n > 0 && g["titles"] == true && worker.demand.detail != Detail::Still {
                view.messages = graph::messages(worker, token)?;
            }
            view.payload = LivePayload::Mail(n);
            (600, 300)
        } else {
            let events = if let Some((from, to)) = worker.demand.calendar_range {
                graph::calendar_between(worker, token, from, to, g["titles"] == true)?
            } else {
                graph::calendar(worker, token, at, g["titles"] == true)?
            };
            let due = graph::next_boundary(&events, at)
                .saturating_sub(now())
                .min(600);
            view.payload = LivePayload::Calendar(events);
            (900, due)
        }
    };
    view.actions = actions;
    view.checked_at = Instant::now();
    view.expires_at = view.checked_at + Duration::from_secs(ttl);
    view.next = Some(view.checked_at + Duration::from_secs(interval.max(1)));
    Ok((view, interval.max(1)))
}
pub fn web_destination(g: &Value) -> http::Result<String> {
    if !matches!(g["category"].as_str(), Some("Personal" | "Work"))
        || !matches!(g["provider"].as_str(), Some("Mail" | "Calendar"))
    {
        return Err(Error::Failed);
    }
    Ok(
        match (g["category"] == "Personal", g["provider"] == "Mail") {
            (true, true) => "https://outlook.live.com/mail/0/inbox",
            (false, true) => "https://outlook.office.com/mail/inbox",
            (true, false) => "https://outlook.live.com/calendar/0/view/day",
            (false, false) => "https://outlook.office.com/calendar/view/day",
        }
        .into(),
    )
}
fn destination(g: &Value) -> http::Result<String> {
    if g["provider"] == "Weather" {
        return weather::destination(g);
    }
    if g["web"] != true {
        return Err(Error::Failed);
    }
    web_destination(g)
}
pub(super) fn run(worker: &Worker, store: &store::Store, mut g: Value) {
    let calendar = g["provider"] == "Calendar";
    let mut offset = http::offset(now());
    let mut view = worker.snapshot(Status::Inactive);
    let mut due = Instant::now();
    let mut previous = now();
    while !worker.cancelled() {
        let wall = now();
        let changed = calendar && (http::offset(wall) != offset || wall.abs_diff(previous) > 90);
        previous = wall;
        if changed {
            offset = http::offset(wall);
            due = Instant::now();
            view.clear(Status::Stale);
            worker.publish(Update::Replace(view.clone()));
        }
        if Instant::now() >= due {
            if let Some(wait) = worker.gate.remaining() {
                due = Instant::now() + wait;
                view.status = Status::Error {
                    message: "Waiting to retry",
                    retry_eligible: false,
                };
                view.next = Some(due);
            } else {
                match fetch(worker, store, &mut g) {
                    Ok((new, seconds)) => {
                        worker.gate.reset();
                        view = new;
                        due = Instant::now() + Duration::from_secs(seconds);
                    }
                    Err(Error::Reauth) if g["provider"] != "Weather" => {
                        if g["provider"] == "Mail" {
                            view.account = g["account"].as_str().map(str::to_owned);
                        }
                        worker.revoke(store, &mut g);
                        view.clear(Status::Error {
                            message: "Sign in again",
                            retry_eligible: false,
                        });
                        worker.publish(Update::Replace(view));
                        return;
                    }
                    Err(e) => {
                        let delay = worker.gate.fail(e);
                        due = Instant::now() + delay;
                        view.fail(Instant::now(), true);
                        view.status = Status::Error {
                            message: "Update failed",
                            retry_eligible: false,
                        };
                        view.next = Some(due);
                        if g["provider"] == "Mail" {
                            view.messages.clear();
                            view.payload = LivePayload::Empty;
                            view.actions = vec![if g["web"] == true { OpenWeb } else { OpenApp }];
                            view.expires_at = due;
                        }
                    }
                }
            }
            if view.provider == "Mail" {
                view.account = g["account"].as_str().map(str::to_owned)
            }
            worker.publish(Update::Replace(view.clone()));
        }
        let wait = due
            .saturating_duration_since(Instant::now())
            .min(Duration::from_secs(30));
        match worker.commands.recv_timeout(wait) {
            Ok((RefreshTile, _)) => due = Instant::now(),
            Ok((OpenForecast | OpenWeb, stamp))
                if !worker.cancelled()
                    && stamp == view.checked_at
                    && Instant::now() < view.expires_at =>
            {
                if !worker.simulated && !destination(&g).is_ok_and(|url| http::open(&url)) {
                    worker.publish(Update::ActionFailed)
                }
            }
            Ok(_) => worker.publish(Update::ActionFailed),
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn worker(
        key: AdapterBinding,
        rows: &[(u32, &str)],
    ) -> (
        Worker,
        mpsc::SyncSender<(TileAction, Instant)>,
        mpsc::Receiver<Update>,
    ) {
        let (output, updates) = mpsc::channel();
        let (tx, commands) = mpsc::sync_channel(1);
        (
            Worker {
                key,
                generation: 1,
                commands,
                output,
                demand: Demand {
                    calendar_range: None,
                    detail: Detail::Full,
                    reduced: false,
                    views: vec![],
                },
                http: Arc::new(http::tests::Fake::new(rows)),
                simulated: true,
                wake: Arc::new(|| {}),
                cancel: Arc::new(false.into()),
                gate: Arc::default(),
            },
            tx,
            updates,
        )
    }
    fn receive(rx: &mpsc::Receiver<Update>) -> TileSnapshot {
        let Update::Replace(view) = rx.recv_timeout(Duration::from_secs(3)).unwrap() else {
            panic!("missing snapshot")
        };
        view
    }
    #[test]
    fn inbox_failure_and_policy_revoke() {
        for code in [401, 403, 429, 503] {
            let id = store::new_id().unwrap();
            let dir = std::env::temp_dir().join(&id);
            let store = store::Store(Some(dir.join("protected.bin")));
            let g = json!({"provider":"Mail","category":"Personal","account":"fixture","access":"private","refresh":"private","expires":now()+3600});
            store.put(&id, g.clone()).unwrap();
            let (w, send, rx) = worker(
                AdapterBinding::Mail(id.clone()),
                &[(200, r#"{"unreadItemCount":0}"#), (code, "")],
            );
            let worker_store = store.clone();
            let join = std::thread::spawn(move || w.run(worker_store, None));
            let v = receive(&rx);
            assert!(matches!(v.payload, LivePayload::Mail(0)));
            assert_eq!(v.expires_at - v.checked_at, Duration::from_secs(600));
            assert_eq!(v.next.unwrap() - v.checked_at, Duration::from_secs(300));
            send.send((RefreshTile, v.checked_at)).unwrap();
            let v = receive(&rx);
            assert!(matches!(v.payload, LivePayload::Empty));
            assert!(!v.actions.contains(&RefreshTile));
            let after = store.get(&id).unwrap();
            if code < 429 {
                assert!(after["access"].is_null() && after["refresh"].is_null());
                assert_eq!(v.warning().unwrap(), "Sign in again");
            } else {
                assert_eq!(after, g);
                assert!(
                    (45..=47).contains(
                        &v.next
                            .unwrap()
                            .saturating_duration_since(Instant::now())
                            .as_secs()
                    )
                );
            }
            drop(send);
            join.join().unwrap();
            store.disconnect(&id).unwrap();
            assert!(store.replace(&id, &g, &g).is_none());
            assert!(store.get(&id).is_none());
            std::fs::remove_file(dir.join("protected.lock")).unwrap();
            std::fs::remove_file(dir.join("protected.bin")).unwrap();
            std::fs::remove_dir(dir).unwrap();
        }
    }
    #[test]
    fn calendar_expiry_no_attention() {
        let (w, _send, _rx) = worker(
            AdapterBinding::Calendar("cal".into()),
            &[(200, r#"{"value":[]}"#)],
        );
        let mut g = json!({"provider":"Calendar","account":"fixture","access":"private","expires":now()+3600});
        let (mut v, delay) = fetch(&w, &store::Store(None), &mut g).unwrap();
        assert_eq!(delay, 600);
        assert!(v.account.is_none());
        assert_eq!(v.expires_at - v.checked_at, Duration::from_secs(900));
        let e = graph::Event {
            start: now() + 130,
            end: now() + 400,
            all_day: false,
            title: Some("Private".into()),
        };
        assert_eq!(
            graph::next_display(std::slice::from_ref(&e), e.start - 130),
            Some(e.start - 120)
        );
        v.payload = LivePayload::Calendar(vec![e]);
        assert!(v.expire(v.expires_at));
        assert!(matches!(v.payload, LivePayload::Empty) && v.actions.is_empty())
    }
    #[test]
    fn disabled_and_cancelled_never_send() {
        let (w, _send, rx) = worker(AdapterBinding::Weather("disabled".into()), &[]);
        w.run(store::Store(None), None);
        assert!(matches!(rx.recv().unwrap(), Update::Failed { .. }));
        let (w, _send, _rx) = worker(AdapterBinding::Weather("cancelled".into()), &[]);
        w.cancel.store(true, Ordering::Release);
        assert!(http::json(&w, "https://api.open-meteo.com/", None).is_err())
    }
}
